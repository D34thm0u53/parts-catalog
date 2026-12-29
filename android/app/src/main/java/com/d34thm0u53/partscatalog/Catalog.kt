package com.d34thm0u53.partscatalog

import org.json.JSONArray
import org.json.JSONObject

/** The tables the app reads. */
val TABLES = listOf(
    "part", "part_type", "location", "manufacturer", "project", "project_status",
    "part_usage", "purchase_order", "order_line",
)

data class Part(
    val id: Long,
    val name: String,
    val mpn: String,
    val description: String,
    val notes: String,
    val value: String,
    val pkg: String,
    val unit: String,
    val datasheetUrl: String,
    val typeId: Long,
    val manufacturerId: Long,
    val locationId: Long,
    val owned: Long,
    val minQuantity: Long,
) {
    /** "5" for pieces, "5 m" when the part has a unit. */
    fun qty(n: Long) = if (unit.isEmpty()) "$n" else "$n $unit"
}

data class Node(val id: Long, val name: String, val parentId: Long)

data class Project(val id: Long, val name: String, val description: String, val statusId: Long)

data class Usage(val partId: Long, val projectId: Long, val quantity: Long, val consumed: Long, val notes: String) {
    /** Still reserved: assigned but not yet used up by building the project. */
    val reserved get() = (quantity - consumed).coerceAtLeast(0)
}

/** Parses one `/sql` response into a map per row, keyed by column name. */
fun parseRows(response: String): List<Map<String, Any>> {
    val result = JSONArray(response).getJSONObject(0)
    val elements = result.getJSONObject("schema").getJSONArray("elements")
    val columns = List(elements.length()) { elements.getJSONObject(it).getJSONObject("name").getString("some") }
    val rows = result.getJSONArray("rows")
    return List(rows.length()) { i ->
        val row = rows.getJSONArray(i)
        columns.indices.associate { columns[it] to row.get(it) }
    }
}

private fun Map<String, Any>.str(key: String) = this[key] as? String ?: ""
private fun Map<String, Any>.num(key: String) = (this[key] as? Number)?.toLong() ?: 0L
private fun Map<String, Any>.flag(key: String) = this[key] as? Boolean ?: false

private val byName = Comparator<String> { a, b -> naturalCompare(a, b) }

/** Case-insensitive, with digit runs compared as numbers ("Bin 2" before "Bin 10"). */
fun naturalCompare(a: String, b: String): Int {
    val chunk = Regex("\\d+|\\D+")
    val x = chunk.findAll(a.lowercase()).map { it.value }.toList()
    val y = chunk.findAll(b.lowercase()).map { it.value }.toList()
    for (i in 0 until minOf(x.size, y.size)) {
        val c = if (x[i][0].isDigit() && y[i][0].isDigit()) x[i].toBigInteger().compareTo(y[i].toBigInteger())
        else x[i].compareTo(y[i])
        if (c != 0) return c
    }
    return x.size - y.size
}

/** A snapshot of the catalog. Id 0 means "none". */
class Catalog(private val tables: Map<String, List<Map<String, Any>>>) {
    private fun rows(table: String) = tables[table].orEmpty()

    val parts = rows("part").map {
        Part(
            it.num("id"), it.str("name"), it.str("mpn"), it.str("description"), it.str("notes"),
            it.str("value"), it.str("package"), it.str("unit"), it.str("datasheet_url"),
            it.num("part_type_id"), it.num("manufacturer_id"), it.num("location_id"),
            it.num("quantity"), it.num("min_quantity"),
        )
    }.sortedWith(compareBy(byName) { it.name })
    val partById = parts.associateBy { it.id }

    private fun tree(table: String) =
        rows(table).map { Node(it.num("id"), it.str("name"), it.num("parent_id")) }.associateBy { it.id }

    private val types = tree("part_type")
    private val locations = tree("location")
    private val manufacturers = rows("manufacturer").associate { it.num("id") to it.str("name") }
    private val statuses = rows("project_status").associate { it.num("id") to it.str("name") }

    val projects = rows("project")
        .map { Project(it.num("id"), it.str("name"), it.str("description"), it.num("project_status_id")) }
        .sortedWith(compareBy(byName) { it.name })
    val projectById = projects.associateBy { it.id }

    private val usages = rows("part_usage").map {
        Usage(it.num("part_id"), it.num("project_id"), it.num("quantity"), it.num("consumed"), it.str("notes"))
    }
    private val usagesByPart = usages.groupBy { it.partId }
    private val usagesByProject = usages.groupBy { it.projectId }

    private val cancelledOrders = rows("purchase_order").filter { it.flag("cancelled") }.map { it.num("id") }.toSet()
    private val onOrderByPart = rows("order_line")
        .filter { it.num("purchase_order_id") !in cancelledOrders }
        .groupBy { it.num("part_id") }
        .mapValues { (_, lines) -> lines.sumOf { (it.num("quantity") - it.num("received")).coerceAtLeast(0) } }

    private fun path(tree: Map<Long, Node>, id: Long): String {
        val names = ArrayDeque<String>()
        val seen = mutableSetOf<Long>()
        var node = tree[id]
        while (node != null && seen.add(node.id)) {
            names.addFirst(node.name)
            node = tree[node.parentId]
        }
        return names.joinToString(" › ")
    }

    fun typePath(part: Part) = path(types, part.typeId)
    fun locationPath(part: Part) = path(locations, part.locationId)
    fun manufacturer(part: Part) = manufacturers[part.manufacturerId].orEmpty()
    fun status(project: Project) = statuses[project.statusId].orEmpty()
    fun usagesOfPart(id: Long) = usagesByPart[id].orEmpty()
    fun usagesOfProject(id: Long) = usagesByProject[id].orEmpty()

    fun reserved(part: Part) = usagesOfPart(part.id).sumOf { it.reserved }
    fun available(part: Part) = part.owned - reserved(part)
    fun onOrder(part: Part) = onOrderByPart[part.id] ?: 0L
    fun isLow(part: Part) = part.minQuantity > 0 && available(part) + onOrder(part) < part.minQuantity

    /**
     * Parts matching any word of [query] in their text, or by equal value ("4k7" finds 4.7kΩ).
     * Parts with more words in their name or part number come first. Mirrors web/src/search.ts.
     */
    fun search(query: String): List<Part> {
        val terms = query.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }.map { it to parseValue(it) }
        if (terms.isEmpty()) return parts
        return parts.mapNotNull { p ->
            val text = listOf(p.name, p.mpn, p.value, p.pkg, p.description, p.notes, manufacturer(p), typePath(p))
                .joinToString("\n").lowercase()
            val own = parseValue(p.value)
            val hit = terms.any { (word, v) -> word in text || (v != null && own != null && sameValue(own, v)) }
            val id = "${p.name}\n${p.mpn}".lowercase()
            if (hit) p to terms.count { (word, _) -> word in id } else null
        }.sortedByDescending { it.second }.map { it.first } // stable: ties stay in name order
    }

    companion object {
        /** From a JSON object of table name to raw `/sql` response (the offline cache format). */
        fun fromResponses(responses: JSONObject) = Catalog(TABLES.associateWith { parseRows(responses.getString(it)) })
    }
}
