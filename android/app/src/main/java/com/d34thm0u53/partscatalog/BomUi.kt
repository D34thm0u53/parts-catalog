package com.d34thm0u53.partscatalog

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

private const val MAX_BOM_CHARS = 200_000

private data class BomRow(val req: Requirement, val part: Part?, val by: MatchedBy?, val chosen: Boolean, val candidates: List<Part>, val ambiguous: Boolean)

private data class Need(val quantity: Long, val notes: List<String>)

private fun Catalog.bomRow(req: Requirement, pick: Long?): BomRow {
    val picked = pick?.let(partById::get)
    if (picked != null) return BomRow(req, picked, null, true, emptyList(), false)
    return when (val m = matchRequirement(req)) {
        is Match.Found -> BomRow(req, m.part, m.by, false, emptyList(), false)
        is Match.Ambiguous -> BomRow(req, null, null, false, m.candidates, true)
        Match.Missing -> {
            // Nothing matched: suggest parts matching any word.
            val words = (listOf(req.reference) + req.fallbacks).joinToString(" ").split(Regex("\\s+")).filter { it.length >= 2 }
            BomRow(req, null, null, false, words.flatMap { search(it).take(5) }.distinct().take(10), false)
        }
    }
}

/** Paste or load a BOM, check it against stock, and set the project's parts from it. */
@Composable
fun BomSection(model: CatalogViewModel, catalog: Catalog, nav: Nav, projectId: Long) {
    var text by rememberSaveable { mutableStateOf("") }
    var checked by rememberSaveable { mutableStateOf("") }
    var prune by rememberSaveable { mutableStateOf(false) }
    var chosen by remember { mutableStateOf(mapOf<Int, Long>()) }
    val context = LocalContext.current
    val load = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) {
            val content = runCatching {
                context.contentResolver.openInputStream(uri)!!.bufferedReader().use { reader ->
                    val buffer = CharArray(MAX_BOM_CHARS + 1)
                    var size = 0
                    while (size < buffer.size) {
                        val n = reader.read(buffer, size, buffer.size - size)
                        if (n < 0) break
                        size += n
                    }
                    require(size <= MAX_BOM_CHARS)
                    String(buffer, 0, size)
                }
            }.getOrNull()
            if (content == null) model.message = "Couldn't read that file (or it's too large)"
            else { text = content; checked = content; chosen = emptyMap() }
        }
    }

    val rows = remember(catalog, checked, chosen) { parseRequirements(checked).map { catalog.bomRow(it, chosen[it.line]) } }
    // Needs per part (duplicate rows are summed).
    val need = rows.filter { it.part != null }.groupBy { it.part!!.id }
        .mapValues { (_, list) -> Need(list.sumOf { it.req.quantity }, list.map { it.req.notes }.filter { it.isNotEmpty() }) }
    val usages = catalog.usagesOfProject(projectId)
    fun usageOf(partId: Long) = usages.firstOrNull { it.partId == partId }
    fun shortfall(part: Part): Long {
        val u = usageOf(part.id)
        val have = catalog.available(part) + (u?.reserved ?: 0) + (u?.consumed ?: 0)
        return ((need[part.id]?.quantity ?: 0) - have).coerceAtLeast(0)
    }
    val unresolved = rows.count { it.part == null }
    val short = need.keys.count { shortfall(catalog.partById.getValue(it)) > 0 }
    val remove = if (prune) usages.filter { it.partId !in need } else emptyList()

    fun apply() {
        model.write(
            "Project parts set from the BOM: ${need.size} part(s)" +
                (if (remove.isEmpty()) "" else ", ${remove.size} removed") +
                (if (unresolved == 0) "" else ", $unresolved line(s) skipped"),
            done = { checked = ""; text = "" },
        ) { api ->
            for ((partId, n) in need) {
                val u = usageOf(partId)
                val note = n.notes.joinToString("; ")
                if (u == null) api.call("add_part_usage", partId, projectId, n.quantity, note)
                else if (u.quantity != n.quantity) {
                    api.call("update_part_usage", u.id, maxOf(n.quantity, u.consumed, 1), note.ifEmpty { u.notes })
                }
            }
            remove.forEach { api.call("remove_part_usage", it.id) }
        }
    }

    Column(Modifier.padding(horizontal = 16.dp)) {
        Text("Lines like \"3 ESP32-S3\" or \"10x 2N2222 -- note\", or a CSV from KiCad, EasyEDA or JLCPCB.")
        TextInput("BOM", text, { text = it.take(MAX_BOM_CHARS) }, lines = 4)
        Actions {
            TextButton(onClick = { checked = text; chosen = emptyMap() }, enabled = text.isNotBlank()) { Text("Check") }
            TextButton(onClick = { load.launch("*/*") }) { Text("Load file") }
        }
    }
    if (checked.isEmpty()) return
    rows.forEach { r ->
        val p = r.part
        val missing = if (p == null) 0 else shortfall(p)
        val status = when {
            p == null -> if (r.ambiguous) "ambiguous" else "missing"
            missing > 0 -> "short $missing" + catalog.onOrder(p).let { if (it > 0) " ($it on order)" else "" }
            else -> "ok"
        }
        val loose = r.by != null && r.by !in listOf(MatchedBy.Id, MatchedBy.Exact)
        ItemRow(
            p?.name ?: r.req.reference,
            listOf(
                status + if (loose) " · ${r.by!!.name.lowercase()} match" else "",
                "asked: ${r.req.reference}",
                r.req.notes,
            ).filter { it.isNotEmpty() }.joinToString("\n"),
            "${r.req.quantity}",
            warn = status != "ok",
            onClick = p?.let { { nav.open("part/${it.id}") } },
        )
        if (p == null || r.chosen || loose) {
            val options = r.candidates.ifEmpty { catalog.parts }
            SelectField(
                if (p == null) "Choose a part" else "Change match",
                listOf(Option(0, "(automatic)")) + partOptions(catalog, options),
                chosen[r.req.line] ?: 0,
            ) { id -> chosen = if (id == 0L) chosen - r.req.line else chosen + (r.req.line to id) }
        }
    }
    Column(Modifier.padding(horizontal = 16.dp)) {
        Text(
            "${rows.size - unresolved} of ${rows.size} line(s) matched" +
                (if (short > 0) ", $short short" else "") +
                (if (unresolved > 0) ", $unresolved unresolved (skipped)" else ""),
        )
        CheckRow("Remove parts not in the BOM" + if (remove.isEmpty()) "" else " (${remove.size})", prune) { prune = it }
        TextButton(onClick = ::apply, enabled = need.isNotEmpty() && !model.busy) { Text("Set project parts from BOM") }
    }
}
