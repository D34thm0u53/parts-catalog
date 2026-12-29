package com.d34thm0u53.partscatalog

import android.net.Uri
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.time.LocalDate

/** Location filter value for "parts with no location". */
private const val NO_LOCATION = -1L

private enum class StockFilter(val label: String) { All("All"), InStock("In stock"), Low("Low") }

@Composable
private fun ChipLabel(text: String) = Text(text, Modifier.fillMaxWidth(), textAlign = TextAlign.Center, maxLines = 1)

@Composable
fun PartsScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav) {
    var query by rememberSaveable { mutableStateOf("") }
    var stock by rememberSaveable { mutableStateOf(StockFilter.All) }
    var type by rememberSaveable { mutableStateOf(0L) }
    var location by rememberSaveable { mutableStateOf(0L) }
    var maker by rememberSaveable { mutableStateOf(0L) }
    var filtering by rememberSaveable { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }

    val parts = remember(catalog, query, stock, type, location, maker) {
        val types = if (type == 0L) null else catalog.types.descendants(type)
        val locations = if (location > 0) catalog.locations.descendants(location) else null
        catalog.search(query).filter {
            (types == null || it.typeId in types) &&
                (if (location == NO_LOCATION) it.locationId == 0L else locations == null || it.locationId in locations) &&
                (maker == 0L || it.manufacturerId == maker) &&
                when (stock) {
                    StockFilter.All -> true
                    StockFilter.InStock -> catalog.available(it) > 0
                    StockFilter.Low -> catalog.isLow(it)
                }
        }
    }

    val context = LocalContext.current
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri: Uri? ->
        if (uri != null) {
            val ok = runCatching {
                context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(catalog.csv().toByteArray()) }
            }.isSuccess
            model.message = if (ok) "Exported ${catalog.parts.size} parts" else "Export failed"
        }
    }

    LazyColumn(Modifier.fillMaxSize()) {
        item {
            SearchBox(query, "Search name, value, package…") { query = it }
            // Equal widths, so the row spans the screen like the search box above it.
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                StockFilter.entries.forEach {
                    FilterChip(selected = stock == it, onClick = { stock = it }, label = { ChipLabel(it.label) }, modifier = Modifier.weight(1f))
                }
                val active = listOf(type, location, maker).count { it != 0L }
                FilterChip(
                    selected = active > 0,
                    onClick = { filtering = !filtering },
                    label = { ChipLabel(if (active > 0) "Filters ($active)" else "Filters") },
                    modifier = Modifier.weight(1f),
                )
            }
            if (filtering) Column(Modifier.padding(horizontal = 16.dp)) {
                SelectField("Type", treeOptions(catalog.types, "All types"), type) { type = it }
                val places = listOf(Option(0, "All locations"), Option(NO_LOCATION, "(no location)")) + treeOptions(catalog.locations)
                SelectField("Location", places, location) { location = it }
                SelectField("Manufacturer", lookupOptions(catalog.manufacturers, "All manufacturers"), maker) { maker = it }
                TextButton(onClick = { type = 0; location = 0; maker = 0 }) { Text("Clear filters") }
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { adding = true }, Modifier.weight(1f)) { Text("+ New part") }
                TextButton(onClick = { export.launch("parts-${LocalDate.now()}.csv") }, Modifier.weight(1f)) { Text("Export CSV") }
            }
            Text(
                "${parts.size} parts · ${parts.sumOf { it.owned }} units",
                Modifier.padding(horizontal = 16.dp),
                style = MaterialTheme.typography.labelMedium,
            )
            if (parts.isEmpty()) Note("No matching parts.")
        }
        items(parts, key = { it.id }) { p ->
            val available = catalog.available(p)
            ItemRow(
                p.name,
                listOf(catalog.locationPath(p).ifEmpty { "No location" }, catalog.typePath(p)).filter { it.isNotEmpty() }.joinToString("\n"),
                p.qty(available),
                warn = available < 0 || catalog.isLow(p),
            ) { nav.open("part/${p.id}") }
        }
    }

    if (adding) {
        PartForm(model, catalog, null, typeId = type, locationId = location.coerceAtLeast(0), manufacturerId = maker, onDismiss = { adding = false }) {
            adding = false
            if (it != null) nav.open("part/$it")
        }
    }
}

/**
 * Creates a part ([part] null) or edits one. [onSaved] gets the new part's id, or null after an
 * edit. A part made for an order starts with quantity 0: it isn't owned until it arrives.
 */
@Composable
fun PartForm(
    model: CatalogViewModel,
    catalog: Catalog,
    part: Part?,
    typeId: Long = 0,
    locationId: Long = 0,
    manufacturerId: Long = 0,
    initialQuantity: String = "1",
    onDismiss: () -> Unit,
    onSaved: (Long?) -> Unit,
) {
    val original = remember { part?.let { catalog.row("part", it.id) } }
    var name by remember { mutableStateOf(part?.name.orEmpty()) }
    var type by remember { mutableStateOf(part?.typeId ?: typeId) }
    var maker by remember { mutableStateOf(part?.manufacturerId ?: manufacturerId) }
    var location by remember { mutableStateOf(part?.locationId ?: locationId) }
    var mpn by remember { mutableStateOf(part?.mpn.orEmpty()) }
    var value by remember { mutableStateOf(part?.value.orEmpty()) }
    var pkg by remember { mutableStateOf(part?.pkg.orEmpty()) }
    var unit by remember { mutableStateOf(part?.unit.orEmpty()) }
    var quantity by remember { mutableStateOf(part?.owned?.toString() ?: initialQuantity) }
    var minimum by remember { mutableStateOf(part?.minQuantity?.toString() ?: "0") }
    var datasheet by remember { mutableStateOf(part?.datasheetUrl.orEmpty()) }
    var description by remember { mutableStateOf(part?.description.orEmpty()) }
    var notes by remember { mutableStateOf(part?.notes.orEmpty()) }
    var another by remember { mutableStateOf(false) }

    val count = quantity.toLongOrNull()?.takeIf { it in 0..UInt.MAX_VALUE.toLong() }
    val floor = minimum.toLongOrNull()?.takeIf { it in 0..UInt.MAX_VALUE.toLong() }

    fun save() {
        val args = arrayOf<Any>(name, type, maker, location, mpn, description, count!!, datasheet, notes, value, pkg, unit, floor!!)
        val known = catalog.partById.keys
        model.write(
            if (part == null) "Added \"${name.trim()}\"" else "Saved",
            done = { after ->
                if (part != null) return@write onSaved(null)
                val id = after.parts.filter { it.id !in known && it.name == name.trim() }.maxOfOrNull { it.id }
                if (another) {
                    // Keep the classification so a batch of similar parts is quick to enter.
                    name = ""; mpn = ""; value = ""; description = ""; notes = ""; datasheet = ""; quantity = initialQuantity; minimum = "0"
                } else {
                    onSaved(id)
                }
            },
        ) { api ->
            if (part == null) {
                api.call("create_part", *args)
            } else {
                api.requireUnchanged("part", part.id, original!!)
                api.call("update_part", part.id, *args)
            }
        }
    }

    FormDialog(
        model,
        if (part == null) "New part" else "Edit part",
        onDismiss,
        ::save,
        saveLabel = if (part == null) "Add part" else "Save",
        valid = name.isNotBlank() && type != 0L && count != null && floor != null,
    ) {
        TextInput("Name", name, { name = it }, capitalize = true)
        SelectField("Type", treeOptions(catalog.types), type) { type = it }
        if (catalog.types.byId.isEmpty()) Text("Create a type first (More › Part types).")
        TextInput("Quantity owned", quantity, { quantity = it }, KeyboardType.Number)
        SelectField("Location", treeOptions(catalog.locations, "(none)"), location) { location = it }
        SelectField("Manufacturer", lookupOptions(catalog.manufacturers, "(none)"), maker) { maker = it }
        TextInput("Part number / model", mpn, { mpn = it })
        val same = catalog.parts.filter { it.id != part?.id && mpn.isNotBlank() && it.mpn.trim().equals(mpn.trim(), ignoreCase = true) }
        if (same.isNotEmpty()) Text("Already in the catalog as ${same.joinToString { it.name }}", color = MaterialTheme.colorScheme.error)
        TextInput("Value (10k, 100nF, 3.3V…)", value, { value = it })
        TextInput("Package (0805, SOT-23, THT…)", pkg, { pkg = it })
        TextInput("Unit (blank = pieces)", unit, { unit = it })
        TextInput("Minimum stock (0 = none)", minimum, { minimum = it }, KeyboardType.Number)
        TextInput("Datasheet URL", datasheet, { datasheet = it }, KeyboardType.Uri)
        TextInput("Description", description, { description = it }, lines = 2, capitalize = true)
        TextInput("Notes", notes, { notes = it }, lines = 3, capitalize = true)
        if (part == null) CheckRow("Add another afterwards", another) { another = it }
    }
}

@Composable
fun PartScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav, id: Long) {
    val part = catalog.partById[id] ?: return Note("This part no longer exists.")
    var editing by remember { mutableStateOf(false) }
    var adjusting by remember { mutableStateOf(false) }
    var assigning by remember { mutableStateOf(false) }
    var ordering by remember { mutableStateOf(false) }
    var allHistory by remember { mutableStateOf(false) }

    val usages = catalog.usagesOfPart(id)
    val lines = catalog.linesOfPart(id)
        .mapNotNull { line -> catalog.orderById[line.orderId]?.let { line to it } }
        .sortedByDescending { it.second.orderedOn }
    val moves = catalog.movements(id)
    fun adjust(delta: Long) = model.write { it.call("adjust_part_quantity", id, delta, "") }

    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Text(
                catalog.locationPath(part).ifEmpty { "No location" },
                Modifier.padding(16.dp),
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
            )
            Field("Available", part.qty(catalog.available(part)) + if (catalog.isLow(part)) " · below minimum" else "")
            Field("Owned", part.qty(part.owned))
            Actions {
                TextButton(onClick = { adjust(-1) }, enabled = !model.busy && part.owned > 0) { Text("− 1") }
                TextButton(onClick = { adjust(1) }, enabled = !model.busy) { Text("+ 1") }
                TextButton(onClick = { adjusting = true }) { Text("Adjust…") }
                TextButton(onClick = { editing = true }) { Text("Edit") }
                ConfirmButton(
                    "Delete",
                    "Delete part \"${part.name}\"${if (usages.isEmpty()) "" else " and its ${usages.size} project assignment(s)"}? This cannot be undone.",
                    !model.busy,
                ) { model.write("Deleted ${part.name}", done = { nav.back() }) { it.call("delete_part", id) } }
            }
            Field("Reserved", catalog.reserved(part).takeIf { it > 0 }?.let(part::qty).orEmpty())
            Field("On order", catalog.onOrder(part).takeIf { it > 0 }?.let(part::qty).orEmpty())
            Field("Minimum stock", part.minQuantity.takeIf { it > 0 }?.let(part::qty).orEmpty())
            Field("Last paid", catalog.lastPrice(id)?.let { "${money(it.price, it.currency)} each" }.orEmpty())
            Heading("Details")
            Field("Part number", part.mpn)
            Field("Value", part.value)
            Field("Package", part.pkg)
            Field("Type", catalog.typePath(part))
            Field("Manufacturer", catalog.manufacturer(part))
            Field("Description", part.description)
            Field("Notes", part.notes)
            LinkButton("Open datasheet", part.datasheetUrl)

            Heading("Used in projects")
            if (usages.isEmpty()) Note("Not used in any project.")
            usages.forEach { u ->
                val project = catalog.projectById[u.projectId]
                UsageRow(model, part, u, project?.name ?: "#${u.projectId}", project?.let(catalog::status).orEmpty()) {
                    nav.open("project/${u.projectId}")
                }
            }
            if (catalog.projects.isNotEmpty()) TextButton(onClick = { assigning = true }) { Text("+ Add to project") }

            Heading("Orders")
            if (lines.isEmpty()) Note("Never ordered.")
            lines.forEach { (line, order) ->
                ItemRow(
                    catalog.orderLabel(order),
                    "${order.orderedOn} · ${catalog.orderStatus(order).label}",
                    "${line.received}/${line.quantity}",
                ) { nav.open("order/${order.id}") }
            }
            TextButton(onClick = { ordering = true }) { Text("+ Add to an order") }

            Heading("Stock history")
            if (moves.isEmpty()) Note("No recorded changes yet.")
        }
        items(if (allHistory) moves else moves.take(10), key = { it.id }) { m ->
            val source = when (m.reason) {
                "received", "unreceived" -> catalog.lines.firstOrNull { it.id == m.refId }?.let { "order/${it.orderId}" }
                "built", "unbuilt" -> catalog.usages.firstOrNull { it.id == m.refId }?.let { "project/${it.projectId}" }
                else -> null
            }
            ItemRow(
                "${if (m.delta > 0) "+" else ""}${m.delta} → ${part.qty(m.quantityAfter)}",
                listOf("${DateUtils.getRelativeTimeSpanString(m.atMicros / 1000)} · ${m.reason}", m.note).filter { it.isNotEmpty() }.joinToString("\n"),
                onClick = source?.let { s -> { nav.open(s) } },
            )
        }
        if (!allHistory && moves.size > 10) item { TextButton(onClick = { allHistory = true }) { Text("Show all ${moves.size}") } }
    }

    if (editing) PartForm(model, catalog, part, onDismiss = { editing = false }) { editing = false }
    if (adjusting) AdjustForm(model, part) { adjusting = false }
    if (assigning) AssignForm(model, catalog, part) { assigning = false }
    if (ordering) AddToOrderForm(model, catalog, nav, part) { ordering = false }
}

@Composable
private fun AdjustForm(model: CatalogViewModel, part: Part, onClose: () -> Unit) {
    var delta by remember { mutableStateOf("") }
    var note by remember { mutableStateOf("") }
    val change = delta.trim().removePrefix("+").toIntOrNull()?.takeIf { it != 0 }
    FormDialog(
        model, "Adjust ${part.name}", onClose,
        onSave = { model.write("${if (change!! > 0) "+" else ""}$change recorded", { onClose() }) { it.call("adjust_part_quantity", part.id, change, note) } },
        saveLabel = "Record",
        valid = change != null,
    ) {
        TextInput("Change (+10 or -2)", delta, { delta = it }, KeyboardType.Text)
        TextInput("Note", note, { note = it }, capitalize = true)
    }
}
