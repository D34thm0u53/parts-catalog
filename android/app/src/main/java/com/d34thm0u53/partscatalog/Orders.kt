package com.d34thm0u53.partscatalog

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import java.time.LocalDate

private val FILTERS = listOf("Open (not fully received)", "Received", "Cancelled", "All orders")

private fun today() = LocalDate.now().toString()

private fun count(text: String, range: LongRange = 1..UInt.MAX_VALUE.toLong()) = text.toLongOrNull()?.takeIf { it in range }

/** Blank means unknown (0). */
private fun price(text: String) = if (text.isBlank()) 0.0 else text.replace(',', '.').toDoubleOrNull()?.takeIf { it >= 0 && it.isFinite() }

private fun statusText(catalog: Catalog, o: Order) =
    catalog.orderStatus(o).label + if (catalog.isOverdue(o, today())) " · overdue" else ""

@Composable
fun OrdersScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav) {
    var filter by rememberSaveable { mutableStateOf(0L) }
    var supplier by rememberSaveable { mutableStateOf(0L) }
    var adding by remember { mutableStateOf(false) }
    val rows = catalog.orders.filter {
        (supplier == 0L || it.supplierId == supplier) && when (filter) {
            0L -> catalog.isOpen(it)
            1L -> catalog.orderStatus(it) == OrderStatus.Received
            2L -> it.cancelled
            else -> true
        }
    }
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Column(Modifier.padding(horizontal = 16.dp)) {
                SelectField("Status", FILTERS.mapIndexed { i, label -> Option(i.toLong(), label) }, filter) { filter = it }
                SelectField("Supplier", lookupOptions(catalog.suppliers, "All suppliers"), supplier) { supplier = it }
            }
            TextButton(onClick = { adding = true }, Modifier.padding(horizontal = 8.dp), enabled = catalog.suppliers.isNotEmpty()) {
                Text("+ New order")
            }
            if (catalog.suppliers.isEmpty()) {
                TextButton(onClick = { nav.open("suppliers") }) { Text("Add a supplier first") }
            }
            Note("${rows.size} order(s) · ${rows.sumOf(catalog::outstanding)} unit(s) to arrive")
        }
        items(rows, key = { it.id }) { o ->
            val expected = if (o.expectedOn.isEmpty()) "" else " · expected ${o.expectedOn}"
            ItemRow(
                catalog.orderLabel(o),
                "${statusText(catalog, o)}\nOrdered ${o.orderedOn}$expected · ${catalog.linesOfOrder(o.id).size} line(s)",
                catalog.outstanding(o).let { if (it > 0) "$it" else "" },
                warn = catalog.isOverdue(o, today()),
            ) { nav.open("order/${o.id}") }
        }
    }
    if (adding) {
        OrderForm(model, catalog, null, supplier, { adding = false }) { id ->
            adding = false
            if (id != null) nav.open("order/$id")
        }
    }
}

@Composable
private fun OrderForm(
    model: CatalogViewModel,
    catalog: Catalog,
    order: Order?,
    initialSupplier: Long,
    onDismiss: () -> Unit,
    onSaved: (Long?) -> Unit,
) {
    val original = remember { order?.let { catalog.row("purchase_order", it.id) } }
    var supplier by remember {
        mutableStateOf(order?.supplierId ?: initialSupplier.takeIf { it != 0L } ?: catalog.suppliers.singleOrNull()?.id ?: 0L)
    }
    var ref by remember { mutableStateOf(order?.ref.orEmpty()) }
    var orderedOn by remember { mutableStateOf(order?.orderedOn ?: today()) }
    var expectedOn by remember { mutableStateOf(order?.expectedOn.orEmpty()) }
    // Default to the currency last used with any order.
    var currency by remember { mutableStateOf(order?.currency ?: catalog.orders.firstOrNull { it.currency.isNotEmpty() }?.currency.orEmpty()) }
    var notes by remember { mutableStateOf(order?.notes.orEmpty()) }
    var cancelled by remember { mutableStateOf(order?.cancelled ?: false) }

    fun save() {
        val known = catalog.orderById.keys
        model.write(
            if (order == null) "Order created" else "Saved",
            done = { after -> onSaved(if (order != null) null else after.orders.filter { it.id !in known }.maxOfOrNull { it.id }) },
        ) { api ->
            if (order == null) {
                api.call("create_purchase_order", supplier, ref, orderedOn, expectedOn, notes, currency)
            } else {
                api.requireUnchanged("purchase_order", order.id, original!!)
                api.call("update_purchase_order", order.id, supplier, ref, orderedOn, expectedOn, cancelled, notes, currency)
            }
        }
    }

    FormDialog(
        model, if (order == null) "New order" else "Edit order", onDismiss, ::save,
        valid = supplier != 0L && orderedOn.isNotBlank(),
    ) {
        SelectField("Supplier", lookupOptions(catalog.suppliers), supplier) { supplier = it }
        TextInput("Order number / reference", ref, { ref = it })
        TextInput("Ordered on (YYYY-MM-DD)", orderedOn, { orderedOn = it })
        TextInput("Expected (YYYY-MM-DD)", expectedOn, { expectedOn = it })
        TextInput("Currency (e.g. AUD)", currency, { currency = it })
        TextInput("Notes", notes, { notes = it }, lines = 2, capitalize = true)
        if (order != null) CheckRow("Cancelled", cancelled) { cancelled = it }
    }
}

@Composable
fun OrderScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav, id: Long) {
    val order = catalog.orderById[id] ?: return Note("This order no longer exists.")
    var editing by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    var creatingPart by remember { mutableStateOf(false) }
    var addPartId by rememberSaveable { mutableStateOf(0L) }

    val lines = catalog.linesOfOrder(id).sortedWith { a, b ->
        naturalCompare(catalog.partById[a.partId]?.name.orEmpty(), catalog.partById[b.partId]?.name.orEmpty())
    }
    val canReceive = !order.cancelled && catalog.orderStatus(order) != OrderStatus.Received

    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Field("Status", statusText(catalog, order))
            Field("Supplier", catalog.supplier(order))
            Field("Reference", order.ref)
            Field("Ordered on", order.orderedOn)
            Field("Expected", order.expectedOn)
            Field("Total", catalog.orderTotal(order)?.let { money(it, order.currency) }.orEmpty())
            Field("Notes", order.notes)
            Actions {
                TextButton(onClick = { editing = true }) { Text("Edit") }
                if (!order.cancelled) {
                    TextButton(onClick = { addPartId = 0; adding = true }) { Text("+ Add line") }
                    TextButton(onClick = { creatingPart = true }) { Text("+ New part") }
                }
                if (canReceive && lines.isNotEmpty()) {
                    ConfirmButton("Receive all", "Add every outstanding unit on this order to stock?", !model.busy) {
                        model.write("Everything received and added to stock") { it.call("receive_order", id) }
                    }
                }
                ConfirmButton("Delete", "Delete this order? Received units stay in stock. This cannot be undone.", !model.busy) {
                    model.write("Order deleted", done = { nav.back() }) { it.call("delete_purchase_order", id) }
                }
            }
            Heading("Lines")
            if (lines.isEmpty()) Note("No lines yet.")
        }
        items(lines, key = { it.id }) { line -> OrderLineRow(model, catalog, nav, order, line, canReceive) }
    }

    if (editing) OrderForm(model, catalog, order, 0, { editing = false }) { editing = false }
    if (adding) AddLineForm(model, catalog, order, addPartId) { adding = false }
    if (creatingPart) {
        PartForm(model, catalog, null, initialQuantity = "0", onDismiss = { creatingPart = false }) { partId ->
            creatingPart = false
            addPartId = partId ?: 0
            adding = true
        }
    }
}

@Composable
private fun OrderLineRow(model: CatalogViewModel, catalog: Catalog, nav: Nav, order: Order, line: Line, canReceive: Boolean) {
    var editing by remember { mutableStateOf(false) }
    var receiving by remember { mutableStateOf(false) }
    var unreceiving by remember { mutableStateOf(false) }
    val part = catalog.partById[line.partId]
    val name = part?.name ?: "#${line.partId}"
    val detail = listOf(
        listOf(part?.mpn.orEmpty(), line.sku, if (line.unitPrice > 0) "${money(line.unitPrice, order.currency)} each" else "")
            .filter { it.isNotEmpty() }.joinToString(" · "),
        line.notes,
    ).filter { it.isNotEmpty() }.joinToString("\n")

    ItemRow(name, detail, "${line.received}/${line.quantity}") { nav.open("part/${line.partId}") }
    Actions {
        if (canReceive && line.remaining > 0) TextButton(onClick = { receiving = true }) { Text("Receive") }
        if (line.received > 0) TextButton(onClick = { unreceiving = true }) { Text("Un-receive") }
        TextButton(onClick = { editing = true }) { Text("Edit") }
        if (line.received == 0L) {
            ConfirmButton("Remove", "Remove $name from this order?", !model.busy) {
                model.write("Line removed") { it.call("remove_order_line", line.id) }
            }
        }
    }

    if (receiving) QuantityForm(model, "Receive $name", "Receive", line.remaining, { receiving = false }) { n ->
        model.write("Received $n × $name", { receiving = false }) { it.call("receive_order_line", line.id, n) }
    }
    if (unreceiving) QuantityForm(model, "Un-receive $name (removes from stock)", "Un-receive", line.received, { unreceiving = false }) { n ->
        model.write("Removed $n from stock", { unreceiving = false }) { it.call("unreceive_order_line", line.id, n) }
    }
    if (editing) {
        val original = remember { catalog.row("order_line", line.id) }
        var quantity by remember { mutableStateOf(line.quantity.toString()) }
        var sku by remember { mutableStateOf(line.sku) }
        var cost by remember { mutableStateOf(if (line.unitPrice > 0) line.unitPrice.toString() else "") }
        var notes by remember { mutableStateOf(line.notes) }
        val n = count(quantity, maxOf(1, line.received)..UInt.MAX_VALUE.toLong())
        FormDialog(
            model, name, { editing = false },
            onSave = {
                model.write("Saved", { editing = false }) { api ->
                    api.requireUnchanged("order_line", line.id, original!!)
                    api.call("update_order_line", line.id, n!!, sku, notes, price(cost)!!)
                }
            },
            valid = n != null && price(cost) != null,
        ) {
            TextInput("Quantity ordered", quantity, { quantity = it }, KeyboardType.Number)
            TextInput("Supplier SKU", sku, { sku = it })
            TextInput("Unit price", cost, { cost = it }, KeyboardType.Decimal)
            TextInput("Notes", notes, { notes = it })
        }
    }
}

@Composable
private fun QuantityForm(model: CatalogViewModel, title: String, action: String, max: Long, onClose: () -> Unit, onSave: (Long) -> Unit) {
    var text by remember { mutableStateOf(max.toString()) }
    val n = count(text, 1..max)
    FormDialog(model, title, onClose, { onSave(n!!) }, saveLabel = action, valid = n != null) {
        TextInput("Quantity (up to $max)", text, { text = it }, KeyboardType.Number)
    }
}

@Composable
private fun AddLineForm(model: CatalogViewModel, catalog: Catalog, order: Order, initialPart: Long, onClose: () -> Unit) {
    // SKU and price default to the last time this part was bought from this supplier.
    fun previous(partId: Long) = catalog.lastLine(partId, order.supplierId)?.first
    var partId by remember { mutableStateOf(initialPart) }
    var quantity by remember { mutableStateOf("1") }
    var sku by remember { mutableStateOf(previous(initialPart)?.sku.orEmpty()) }
    var cost by remember { mutableStateOf(previous(initialPart)?.unitPrice?.takeIf { it > 0 }?.toString().orEmpty()) }
    var notes by remember { mutableStateOf("") }
    val n = count(quantity)
    FormDialog(
        model, "Add line", onClose,
        onSave = {
            model.write("Added", { onClose() }) { it.call("add_order_line", order.id, partId, n!!, sku, notes, price(cost)!!) }
        },
        saveLabel = "Add",
        valid = partId != 0L && n != null && price(cost) != null,
    ) {
        SelectField("Part", partOptions(catalog), partId, search = { partOptions(catalog, catalog.search(it)) }) {
            partId = it
            sku = previous(it)?.sku.orEmpty()
            cost = previous(it)?.unitPrice?.takeIf { p -> p > 0 }?.toString().orEmpty()
        }
        TextInput("Quantity", quantity, { quantity = it }, KeyboardType.Number)
        TextInput("Supplier SKU", sku, { sku = it })
        TextInput("Unit price", cost, { cost = it }, KeyboardType.Decimal)
        TextInput("Notes", notes, { notes = it })
    }
}

/** From a part's page: put it on an open order. */
@Composable
fun AddToOrderForm(model: CatalogViewModel, catalog: Catalog, nav: Nav, part: Part, onClose: () -> Unit) {
    val open = catalog.orders.filter(catalog::isOpen)
    var orderId by remember { mutableStateOf(open.singleOrNull()?.id ?: 0L) }
    var quantity by remember { mutableStateOf(catalog.toBuy(part).coerceAtLeast(1).toString()) }
    var creating by remember { mutableStateOf(false) }
    val n = count(quantity)
    FormDialog(
        model, "Add to an order", onClose,
        onSave = {
            val prev = catalog.lastLine(part.id, catalog.orderById[orderId]?.supplierId)?.first
            model.write("Added to order", { onClose() }) {
                it.call("add_order_line", orderId, part.id, n!!, prev?.sku.orEmpty(), "", prev?.unitPrice ?: 0.0)
            }
        },
        saveLabel = "Add",
        valid = orderId != 0L && n != null,
    ) {
        SelectField("Open order", open.map { Option(it.id, "${catalog.orderLabel(it)} (${it.orderedOn})") }, orderId) { orderId = it }
        TextInput("Quantity", quantity, { quantity = it }, KeyboardType.Number)
        if (catalog.suppliers.isEmpty()) Text("An order needs a supplier (More › Suppliers).")
        else TextButton(onClick = { creating = true }) { Text("+ New order") }
    }
    if (creating) {
        OrderForm(model, catalog, null, 0, { creating = false }) { id ->
            creating = false
            if (id != null) orderId = id
        }
    }
}

/** What to buy: over-reserved parts and parts below their minimum. Can become an order. */
@Composable
fun BuyScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav) {
    var skipped by remember { mutableStateOf(setOf<Long>()) }
    var supplier by rememberSaveable { mutableStateOf(0L) }
    val supplierId = supplier.takeIf { id -> catalog.suppliers.any { it.id == id } } ?: catalog.suppliers.singleOrNull()?.id ?: 0L
    val forProjects = { p: Part -> catalog.available(p) + catalog.onOrder(p) < 0 }
    val rows = catalog.parts.filter { catalog.toBuy(it) > 0 }.sortedByDescending(forProjects)
    val chosen = rows.filter { it.id !in skipped }

    fun createOrder() {
        val currency = catalog.orders.firstOrNull { it.supplierId == supplierId && it.currency.isNotEmpty() }?.currency
            ?: catalog.orders.firstOrNull { it.currency.isNotEmpty() }?.currency.orEmpty()
        val known = catalog.orderById.keys
        model.write(
            "Order created with ${chosen.size} line(s). Receive it when it arrives.",
            done = { after -> after.orders.filter { it.id !in known }.maxOfOrNull { it.id }?.let { nav.open("order/$it") } },
        ) { api ->
            api.call("create_purchase_order", supplierId, "", today(), "", "From the shopping list", currency)
            val order = parseRows(api.sql("SELECT * FROM purchase_order"))
                .filter { it.num("id") !in known && it.num("supplier_id") == supplierId && it.str("notes") == "From the shopping list" }
                .maxOfOrNull { it.num("id") } ?: throw ServerException("The order was created but could not be found; see Orders")
            for (p in chosen) {
                val prev = catalog.lastLine(p.id, supplierId)?.first
                api.call("add_order_line", order, p.id, catalog.toBuy(p), prev?.sku.orEmpty(), "", prev?.unitPrice ?: 0.0)
            }
        }
    }

    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Note("Parts that projects have reserved more of than you own (counting what's on order), and parts below their minimum stock.")
            if (rows.isEmpty()) Note("Nothing to buy.")
        }
        items(rows, key = { it.id }) { p ->
            val last = catalog.lastLine(p.id)
            val price = catalog.lastPrice(p.id)
            val bought = if (last == null) "Never ordered" else listOfNotNull(
                catalog.supplier(last.second),
                last.first.sku.ifEmpty { null },
                price?.let { money(it.price, it.currency) },
            ).joinToString(" · ")
            val why = if (forProjects(p)) "Needed by projects" else "Below minimum ${p.minQuantity}"
            ItemRow(
                p.name,
                "$why · ${catalog.available(p)} avail., ${catalog.onOrder(p)} on order\n$bought",
                p.qty(catalog.toBuy(p)),
                warn = forProjects(p),
            ) { nav.open("part/${p.id}") }
            CheckRow("Include in order", p.id !in skipped) { skipped = if (it) skipped - p.id else skipped + p.id }
        }
        if (rows.isNotEmpty()) item {
            Column(Modifier.padding(16.dp)) {
                if (catalog.suppliers.isEmpty()) {
                    TextButton(onClick = { nav.open("suppliers") }) { Text("Add a supplier to order these") }
                } else {
                    SelectField("Supplier", lookupOptions(catalog.suppliers), supplierId) { supplier = it }
                    TextButton(onClick = ::createOrder, enabled = supplierId != 0L && chosen.isNotEmpty() && !model.busy) {
                        Text("Create order for ${chosen.size} part(s)")
                    }
                }
            }
        }
    }
}
