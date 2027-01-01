package com.d34thm0u53.partscatalog

// BOM parsing and matching, ported from web/src/search.ts (which mirrors the CLI).

enum class MatchedBy { Id, Exact, Value, Partial, Search }

sealed interface Match {
    data class Found(val part: Part, val by: MatchedBy) : Match
    data class Ambiguous(val candidates: List<Part>) : Match
    data object Missing : Match
}

data class Requirement(
    val line: Int,
    val reference: String,
    val quantity: Long,
    val notes: String,
    /** Tried in order when [reference] matches nothing. */
    val fallbacks: List<String> = emptyList(),
)

private val SPACES = Regex("\\s+")

private fun norm(s: String) = s.trim().replace(SPACES, " ").lowercase()

private fun pick(list: List<Part>, by: MatchedBy): Match? = when {
    list.size == 1 -> Match.Found(list[0], by)
    list.size > 1 -> Match.Ambiguous(list)
    else -> null
}

/** "10k 0805" → parts with value 10k that also contain "0805" (package sizes aren't values). */
private fun Catalog.matchByValue(raw: String): List<Part> {
    val words = raw.trim().split(SPACES)
    var values = words.mapIndexedNotNull { i, w ->
        val v = if (Regex("^0[0-9].*").matches(w)) null else parseValue(w)
        v?.let { Triple(i, w, it) }
    }
    if (values.size > 1) values = values.filter { (_, w, _) -> w.any { it !in "0123456789." } }
    if (values.size != 1) return emptyList()
    val (index, _, value) = values[0]
    val rest = words.filterIndexed { i, _ -> i != index }.joinToString(" ")
    val withValue = parts.filter { p -> parseValue(p.value)?.let { sameValue(it, value) } == true }
    return if (rest.isEmpty()) withValue else search(rest, withValue)
}

/** Id ("#12"), exact name/part number, value, unique substring, unique search hit. Never guesses. */
fun Catalog.matchPart(reference: String): Match {
    val raw = reference.trim()
    if (raw.isEmpty()) return Match.Missing
    Regex("^#(\\d+)$").find(raw)?.let { m ->
        val p = m.groupValues[1].toLongOrNull()?.let(partById::get)
        return if (p != null) Match.Found(p, MatchedBy.Id) else Match.Missing
    }
    val n = norm(raw)
    var exact = parts.filter { norm(it.name) == n || (it.mpn.isNotEmpty() && norm(it.mpn) == n) }
    val byId = raw.toLongOrNull()?.let(partById::get)
    if (byId != null && byId !in exact) exact = listOf(byId) + exact
    return pick(exact, MatchedBy.Exact)
        ?: pick(matchByValue(raw), MatchedBy.Value)
        ?: pick(parts.filter { n in norm(it.name) || (it.mpn.isNotEmpty() && n in norm(it.mpn)) }, MatchedBy.Partial)
        ?: pick(search(raw), MatchedBy.Search)
        ?: Match.Missing
}

fun Catalog.matchRequirement(r: Requirement): Match {
    var m = matchPart(r.reference)
    for (alt in r.fallbacks) {
        if (m != Match.Missing) break
        m = matchPart(alt)
    }
    return m
}

private fun parseLine(text: String, line: Int): Requirement? {
    var body = text.trim()
    if (body.isEmpty() || body == "#" || body.startsWith("# ")) return null
    var notes = ""
    val dash = body.indexOf(" -- ")
    if (dash >= 0) {
        notes = body.substring(dash + 4).trim()
        body = body.substring(0, dash).trim()
    }
    // "<qty>[x] <part>": whitespace must follow the quantity, so "2N2222" stays a reference.
    val m = Regex("^(\\d+)(?:\\s*[xX×]\\s+|\\s+)(.+)$").find(body)
    return if (m != null) {
        Requirement(line, m.groupValues[2].trim(), (m.groupValues[1].toLongOrNull() ?: 1).coerceAtLeast(1), notes)
    } else {
        Requirement(line, body, 1, notes)
    }
}

/** Minimal CSV parser: quoted fields, doubled quotes, any delimiter. */
fun parseCsv(text: String, delimiter: Char = ','): List<List<String>> {
    val rows = mutableListOf<List<String>>()
    var row = mutableListOf<String>()
    val field = StringBuilder()
    var quoted = false
    var i = 0
    fun endField() {
        row.add(field.toString())
        field.clear()
    }
    while (i < text.length) {
        val ch = text[i]
        when {
            quoted && ch == '"' && text.getOrNull(i + 1) == '"' -> { field.append('"'); i++ }
            quoted && ch == '"' -> quoted = false
            quoted -> field.append(ch)
            ch == '"' -> quoted = true
            ch == delimiter -> endField()
            ch == '\n' || ch == '\r' -> {
                if (ch == '\r' && text.getOrNull(i + 1) == '\n') i++
                endField()
                rows.add(row)
                row = mutableListOf()
            }
            else -> field.append(ch)
        }
        i++
    }
    if (field.isNotEmpty() || row.isNotEmpty()) {
        endField()
        rows.add(row)
    }
    return rows.filter { r -> r.any { it.isNotBlank() } }
}

private val BOM_COLUMNS = mapOf(
    "qty" to "qty quantity count",
    "refs" to "reference references designator designators ref refs",
    "value" to "value comment name val",
    "mpn" to "mpn manufacturerpart manufacturerpartnumber mfrpart mfrpartnumber mfrno partnumber lcscpart lcscpartnumber lcsc supplierpart",
    "footprint" to "footprint package",
    "dnp" to "dnp donotpopulate exclude",
).flatMap { (column, names) -> names.split(" ").map { it to column } }.toMap()

/** "Resistor_SMD:R_0805_2012Metric" → "0805", "Package_TO_SOT_SMD:SOT-23" → "SOT-23". */
fun packageFromFootprint(footprint: String): String {
    val f = footprint.trim()
    val words = f.split(Regex("[^A-Za-z0-9]"))
    val size = listOf("01005", "0201", "0402", "0603", "0805", "1206", "1210", "1812", "2010", "2512").firstOrNull { it in words }
    if (size != null) return size
    val lib = if (':' in f) f.substringBefore(':') else ""
    val name = f.substringAfter(':')
    if ("THT" in lib.uppercase() && !name.uppercase().startsWith("DIP")) return "THT"
    return name.substringBefore('_').trim()
}

private fun parseBom(text: String): List<Requirement>? {
    val clean = text.removePrefix("\uFEFF")
    val header = clean.lineSequence().firstOrNull { it.isNotBlank() } ?: return null
    val delimiter = listOf(',', ';', '\t').maxBy { d -> header.count { it == d } }
    if (delimiter !in header) return null
    val table = parseCsv(clean, delimiter)
    val cols = table.first().map { BOM_COLUMNS[it.lowercase().filter(Char::isLetterOrDigit)] }
    if (!("value" in cols || "mpn" in cols) || !("qty" in cols || "refs" in cols)) return null
    return table.drop(1).mapIndexedNotNull { i, r ->
        fun get(c: String) = cols.indices.filter { cols[it] == c }
            .map { r.getOrNull(it).orEmpty().trim() }.firstOrNull { it.isNotEmpty() }.orEmpty()
        val dnp = get("dnp").lowercase()
        val value = get("value")
        val mpn = get("mpn")
        if ((dnp.isNotEmpty() && dnp !in listOf("0", "no", "false", "n")) || (value.isEmpty() && mpn.isEmpty())) return@mapIndexedNotNull null
        val refs = get("refs").split(Regex("[\\s,;]+")).filter { it.isNotEmpty() }
        val quantity = (get("qty").toLongOrNull()?.takeIf { it != 0L } ?: refs.size.toLong()).coerceAtLeast(1)
        val pkg = packageFromFootprint(get("footprint"))
        val candidates = listOf(mpn, if (pkg.isNotEmpty() && value.isNotEmpty()) "$value $pkg" else value, value)
            .filter { it.isNotEmpty() }.distinct()
        Requirement(i + 2, candidates[0], quantity, refs.joinToString(" "), candidates.drop(1))
    }
}

/** Requirement lines ("3 ESP32-S3", "2 AMS1117 -- 3.3V rail") or a KiCad / EasyEDA / JLCPCB BOM CSV. */
fun parseRequirements(text: String): List<Requirement> =
    parseBom(text) ?: text.split(Regex("\\r?\\n")).mapIndexedNotNull { i, l -> parseLine(l, i + 1) }
