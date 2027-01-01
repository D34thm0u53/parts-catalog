package com.d34thm0u53.partscatalog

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
    val updatedAt: Long,
) {
    /** "5" for pieces, "5 m" when the part has a unit. */
    fun qty(n: Long) = if (unit.isEmpty()) "$n" else "$n $unit"
}

/** A part type or a storage location. */
data class Node(val id: Long, val name: String, val parentId: Long, val description: String, val sortOrder: Long)

/** A manufacturer, supplier (with [website]) or project status (with [sortOrder]). */
data class Lookup(val id: Long, val name: String, val website: String, val sortOrder: Long)

data class Project(val id: Long, val name: String, val description: String, val statusId: Long, val url: String, val updatedAt: Long)

data class Usage(
    val id: Long, val partId: Long, val projectId: Long,
    val quantity: Long, val consumed: Long, val notes: String,
) {
    /** Still reserved: assigned but not yet used up by building the project. */
    val reserved get() = (quantity - consumed).coerceAtLeast(0)
}

data class Order(
    val id: Long, val supplierId: Long, val ref: String, val orderedOn: String, val expectedOn: String,
    val cancelled: Boolean, val notes: String, val currency: String,
)

data class Line(
    val id: Long, val orderId: Long, val partId: Long, val quantity: Long, val received: Long,
    val sku: String, val notes: String, val unitPrice: Double,
) {
    val remaining get() = (quantity - received).coerceAtLeast(0)
}

data class Movement(
    val id: Long, val partId: Long, val delta: Long, val quantityAfter: Long,
    val reason: String, val refId: Long, val note: String, val atMicros: Long,
)

enum class OrderStatus(val label: String) {
    Open("Open"), Partial("Partly received"), Received("Received"), Cancelled("Cancelled")
}

data class Price(val price: Double, val currency: String)

/** Everything read from the server, as the generated SDK types. */
data class Tables(
    val parts: List<module_bindings.Part> = emptyList(),
    val partTypes: List<module_bindings.PartType> = emptyList(),
    val locations: List<module_bindings.Location> = emptyList(),
    val manufacturers: List<module_bindings.Manufacturer> = emptyList(),
    val projects: List<module_bindings.Project> = emptyList(),
    val statuses: List<module_bindings.ProjectStatus> = emptyList(),
    val usages: List<module_bindings.PartUsage> = emptyList(),
    val suppliers: List<module_bindings.Supplier> = emptyList(),
    val orders: List<module_bindings.PurchaseOrder> = emptyList(),
    val lines: List<module_bindings.OrderLine> = emptyList(),
    val movements: List<module_bindings.StockMovement> = emptyList(),
)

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

/** Part types or locations. A node whose parent is missing shows at the top level. */
class Tree(nodes: List<Node>) {
    val byId = nodes.associateBy { it.id }
    private val children = nodes
        .sortedWith(compareBy<Node> { it.sortOrder }.thenBy(byName) { it.name })
        .groupBy { if (it.parentId in byId) it.parentId else 0L }

    fun children(id: Long) = children[id].orEmpty()

    fun path(id: Long, separator: String = " › "): String {
        val names = ArrayDeque<String>()
        val seen = mutableSetOf<Long>()
        var node = byId[id]
        while (node != null && seen.add(node.id)) {
            names.addFirst(node.name)
            node = byId[node.parentId]
        }
        return names.joinToString(separator)
    }

    /** [id] and every id below it. */
    fun descendants(id: Long): Set<Long> {
        val out = mutableSetOf<Long>()
        val stack = ArrayDeque(listOf(id))
        while (stack.isNotEmpty()) {
            val next = stack.removeLast()
            if (out.add(next)) children(next).forEach { stack.add(it.id) }
        }
        return out
    }

    /** Depth-first with depths, skipping the subtree at [exclude]. */
    fun flatten(exclude: Long = 0): List<Pair<Node, Int>> {
        val out = mutableListOf<Pair<Node, Int>>()
        fun walk(parent: Long, depth: Int) {
            for (node in children(parent)) {
                if (node.id == exclude) continue
                out.add(node to depth)
                walk(node.id, depth + 1)
            }
        }
        walk(0, 0)
        return out
    }
}

/** A snapshot of the catalog. Id 0 means "none". */
class Catalog(private val tables: Tables) {
    /** The row as read, used to detect changes made elsewhere before overwriting it. */
    fun row(table: String, id: Long): Any? {
        val key = id.toULong()
        return when (table) {
            "part" -> tables.parts.firstOrNull { it.id == key }
            "project" -> tables.projects.firstOrNull { it.id == key }
            "purchase_order" -> tables.orders.firstOrNull { it.id == key }
            "order_line" -> tables.lines.firstOrNull { it.id == key }
            else -> error("No row lookup for $table")
        }
    }

    val parts = tables.parts.map {
        Part(
            it.id.toLong(), it.name, it.mpn, it.description, it.notes, it.value, it.`package`, it.unit, it.datasheetUrl,
            it.partTypeId.toLong(), it.manufacturerId.toLong(), it.locationId.toLong(),
            it.quantity.toLong(), it.minQuantity.toLong(), it.updatedAt.microsSinceUnixEpoch,
        )
    }.sortedWith(compareBy(byName) { it.name })
    val partById = parts.associateBy { it.id }

    val types = Tree(tables.partTypes.map { Node(it.id.toLong(), it.name, it.parentId.toLong(), it.description, it.sortOrder.toLong()) })
    val locations = Tree(tables.locations.map { Node(it.id.toLong(), it.name, it.parentId.toLong(), it.description, it.sortOrder.toLong()) })

    private fun sorted(rows: List<Lookup>) = rows.sortedWith(compareBy<Lookup> { it.sortOrder }.thenBy(byName) { it.name })

    val manufacturers = sorted(tables.manufacturers.map { Lookup(it.id.toLong(), it.name, it.website, 0) })
    val suppliers = sorted(tables.suppliers.map { Lookup(it.id.toLong(), it.name, it.website, 0) })
    val statuses = sorted(tables.statuses.map { Lookup(it.id.toLong(), it.name, "", it.sortOrder.toLong()) })
    private val manufacturerName = manufacturers.associate { it.id to it.name }
    private val supplierName = suppliers.associate { it.id to it.name }
    private val statusName = statuses.associate { it.id to it.name }

    val projects = tables.projects
        .map {
            Project(it.id.toLong(), it.name, it.description, it.projectStatusId.toLong(), it.url, it.updatedAt.microsSinceUnixEpoch)
        }
        .sortedWith(compareBy(byName) { it.name })
    val projectById = projects.associateBy { it.id }

    val usages = tables.usages.map {
        Usage(it.id.toLong(), it.partId.toLong(), it.projectId.toLong(), it.quantity.toLong(), it.consumed.toLong(), it.notes)
    }.sortedBy { it.id }
    private val usagesByPart = usages.groupBy { it.partId }
    private val usagesByProject = usages.groupBy { it.projectId }

    /** Newest first. */
    val orders = tables.orders.map {
        Order(
            it.id.toLong(), it.supplierId.toLong(), it.orderRef, it.orderedOn, it.expectedOn,
            it.cancelled, it.notes, it.currency,
        )
    }.sortedWith(compareByDescending<Order> { it.orderedOn }.thenByDescending { it.id })
    val orderById = orders.associateBy { it.id }

    val lines = tables.lines.map {
        Line(
            it.id.toLong(), it.purchaseOrderId.toLong(), it.partId.toLong(), it.quantity.toLong(), it.received.toLong(),
            it.supplierSku, it.notes, it.unitPrice,
        )
    }.sortedBy { it.id }
    private val linesByOrder = lines.groupBy { it.orderId }
    private val linesByPart = lines.groupBy { it.partId }
    private val onOrderByPart = lines
        .filter { orderById[it.orderId]?.cancelled == false }
        .groupBy { it.partId }
        .mapValues { (_, list) -> list.sumOf { it.remaining } }

    /** Newest first. */
    private val movementsByPart = tables.movements.map {
        Movement(
            it.id.toLong(), it.partId.toLong(), it.delta, it.quantityAfter.toLong(),
            it.reason, it.refId.toLong(), it.note, it.at.microsSinceUnixEpoch,
        )
    }.sortedByDescending { it.id }.groupBy { it.partId }

    fun typePath(part: Part) = types.path(part.typeId)
    fun locationPath(part: Part) = locations.path(part.locationId)
    fun manufacturer(part: Part) = manufacturerName[part.manufacturerId].orEmpty()
    fun status(project: Project) = statusName[project.statusId].orEmpty()
    fun usagesOfPart(id: Long) = usagesByPart[id].orEmpty()
    fun usagesOfProject(id: Long) = usagesByProject[id].orEmpty()
    fun linesOfOrder(id: Long) = linesByOrder[id].orEmpty()
    fun linesOfPart(id: Long) = linesByPart[id].orEmpty()
    fun movements(partId: Long) = movementsByPart[partId].orEmpty()

    fun reserved(part: Part) = usagesOfPart(part.id).sumOf { it.reserved }
    fun available(part: Part) = part.owned - reserved(part)
    fun onOrder(part: Part) = onOrderByPart[part.id] ?: 0L
    fun isLow(part: Part) = part.minQuantity > 0 && available(part) + onOrder(part) < part.minQuantity

    /** Units to buy to cover reservations and get back to the minimum. */
    fun toBuy(part: Part) = (part.minQuantity - (available(part) + onOrder(part))).coerceAtLeast(0)

    fun orderLabel(o: Order) = "${supplierName[o.supplierId] ?: "?"} · ${o.ref.ifEmpty { "#${o.id}" }}"
    fun supplier(o: Order) = supplierName[o.supplierId].orEmpty()

    fun orderStatus(o: Order): OrderStatus {
        if (o.cancelled) return OrderStatus.Cancelled
        val list = linesOfOrder(o.id)
        return when {
            list.isNotEmpty() && list.all { it.remaining == 0L } -> OrderStatus.Received
            list.any { it.received > 0 } -> OrderStatus.Partial
            else -> OrderStatus.Open
        }
    }

    fun isOpen(o: Order) = orderStatus(o).let { it == OrderStatus.Open || it == OrderStatus.Partial }

    /** Open and past its expected date ([today] as YYYY-MM-DD). */
    fun isOverdue(o: Order, today: String) = isOpen(o) && o.expectedOn.isNotEmpty() && o.expectedOn < today

    fun outstanding(o: Order) = if (o.cancelled) 0L else linesOfOrder(o.id).sumOf { it.remaining }

    fun orderTotal(o: Order): Double? {
        val list = linesOfOrder(o.id)
        return if (list.any { it.unitPrice > 0 }) list.sumOf { it.quantity * it.unitPrice } else null
    }

    /** The most recent order line for a part, skipping cancelled orders. */
    fun lastLine(partId: Long, supplierId: Long? = null, priced: Boolean = false): Pair<Line, Order>? {
        for (order in orders) {
            if (order.cancelled || (supplierId != null && order.supplierId != supplierId)) continue
            val line = linesOfOrder(order.id).firstOrNull { it.partId == partId && (!priced || it.unitPrice > 0) }
            if (line != null) return line to order
        }
        return null
    }

    fun lastPrice(partId: Long) = lastLine(partId, priced = true)?.let { (line, order) -> Price(line.unitPrice, order.currency) }

    /**
     * Parts in [pool] matching any word of [query] in their text, or by equal value ("4k7" finds
     * 4.7kΩ). Parts with more words in their name or part number come first. Mirrors web/src/search.ts.
     */
    fun search(query: String, pool: List<Part> = parts): List<Part> {
        val terms = query.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }.map { it to parseValue(it) }
        if (terms.isEmpty()) return pool
        return pool.mapNotNull { p ->
            val text = listOf(p.name, p.mpn, p.value, p.pkg, p.description, p.notes, manufacturer(p), typePath(p))
                .joinToString("\n").lowercase()
            val own = parseValue(p.value)
            val hit = terms.any { (word, v) -> word in text || (v != null && own != null && sameValue(own, v)) }
            val id = "${p.name}\n${p.mpn}".lowercase()
            if (hit) p to terms.count { (word, _) -> word in id } else null
        }.sortedByDescending { it.second }.map { it.first } // stable: ties stay in name order
    }

    /** Every part as CSV, with the columns `parts export --format csv` writes. */
    fun csv(): String {
        fun cell(v: Any): String {
            val s = v.toString()
            return if (s.any { it in ",\"\n\r" }) "\"${s.replace("\"", "\"\"")}\"" else s
        }
        val head = listOf(
            "id", "name", "type", "quantity", "unit", "location", "manufacturer", "mpn", "value", "package",
            "min_quantity", "description", "datasheet_url", "notes", "available", "on_order",
        )
        val body = parts.map {
            listOf(
                it.id, it.name, types.path(it.typeId, "/"), it.owned, it.unit, locations.path(it.locationId, "/"),
                manufacturer(it), it.mpn, it.value, it.pkg, it.minQuantity, it.description, it.datasheetUrl,
                it.notes, available(it), onOrder(it),
            )
        }
        return "\uFEFF" + (listOf(head) + body).joinToString("") { row -> row.joinToString(",") { cell(it) } + "\r\n" }
    }
}
