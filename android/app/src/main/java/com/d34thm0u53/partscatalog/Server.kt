package com.d34thm0u53.partscatalog

import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.DbConnection
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.EventContext
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.Status
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.bsatn.BsatnReader
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.bsatn.BsatnWriter
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.type.Identity
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull
import module_bindings.RemoteReducers
import module_bindings.db
import module_bindings.reducers

/** A rule the server rejected a change with; the message is meant for the user. */
class ServerException(message: String) : IOException(message)

/** The web socket address for a server given as http(s), ws(s) or a bare host. */
fun socketUrl(host: String): String {
    val h = host.trim().trimEnd('/')
    return when {
        h.startsWith("http://") -> "ws://" + h.removePrefix("http://")
        h.startsWith("https://") -> "wss://" + h.removePrefix("https://")
        "://" in h -> h
        else -> "wss://$h"
    }
}

/** Copies the SDK's live row cache. */
fun DbConnection.tables() = Tables(
    db.part.all(), db.partType.all(), db.location.all(), db.manufacturer.all(), db.project.all(), db.projectStatus.all(),
    db.partUsage.all(), db.supplier.all(), db.purchaseOrder.all(), db.orderLine.all(), db.stockMovement.all(),
)

private const val CACHE_VERSION = 1

/** The offline copy: the same binary rows the server sends. */
fun Tables.toBytes(): ByteArray {
    val w = BsatnWriter()
    fun <T> list(rows: List<T>, encode: T.(BsatnWriter) -> Unit) {
        w.writeI32(rows.size)
        rows.forEach { it.encode(w) }
    }
    w.writeI32(CACHE_VERSION)
    list(parts) { encode(it) }
    list(partTypes) { encode(it) }
    list(locations) { encode(it) }
    list(manufacturers) { encode(it) }
    list(projects) { encode(it) }
    list(statuses) { encode(it) }
    list(usages) { encode(it) }
    list(suppliers) { encode(it) }
    list(orders) { encode(it) }
    list(lines) { encode(it) }
    list(movements) { encode(it) }
    return w.toByteArray()
}

fun tablesFromBytes(bytes: ByteArray): Tables {
    val r = BsatnReader(bytes)
    require(r.readI32() == CACHE_VERSION)
    fun <T> list(decode: (BsatnReader) -> T): List<T> = List(r.readI32()) { decode(r) }
    return Tables(
        list(module_bindings.Part::decode), list(module_bindings.PartType::decode), list(module_bindings.Location::decode),
        list(module_bindings.Manufacturer::decode), list(module_bindings.Project::decode),
        list(module_bindings.ProjectStatus::decode), list(module_bindings.PartUsage::decode),
        list(module_bindings.Supplier::decode), list(module_bindings.PurchaseOrder::decode),
        list(module_bindings.OrderLine::decode), list(module_bindings.StockMovement::decode),
    )
}

private const val REPLY_TIMEOUT_MS = 15_000L

/** Makes changes over one live connection. */
class Writer(private val conn: DbConnection) {
    /** The catalog as this connection sees it right now. */
    fun current() = Catalog(conn.tables())

    /**
     * Calls a reducer by name and waits for the server's verdict. Arguments are in the order the
     * server declares them; ids and counts may be any whole number type.
     */
    suspend fun call(reducer: String, vararg args: Any) {
        if (!conn.isActive) throw IOException("Not connected")
        val result = CompletableDeferred<Status>()
        conn.reducers.send(reducer, args) { result.complete(it.status) }
        // A dropped connection discards the reply, and the change may or may not have applied.
        val status = withTimeoutOrNull(REPLY_TIMEOUT_MS) { result.await() }
            ?: throw IOException("No reply from the server. Check whether the change was made before trying again.")
        if (status is Status.Failed) throw ServerException(status.message)
    }
}

/** The one place names and loosely typed arguments meet the generated, typed reducer calls. */
private fun RemoteReducers.send(reducer: String, a: Array<out Any>, done: (EventContext.Reducer<*>) -> Unit) {
    fun id(i: Int) = (a[i] as Number).toLong().toULong()
    fun count(i: Int) = (a[i] as Number).toLong().toUInt()
    fun int(i: Int) = (a[i] as Number).toInt()
    fun str(i: Int) = a[i] as String
    fun flag(i: Int) = a[i] as Boolean
    fun money(i: Int) = (a[i] as Number).toDouble()
    fun who(i: Int) = Identity.fromHexString(str(i))
    when (reducer) {
        "create_part" -> createPart(str(0), id(1), id(2), id(3), str(4), str(5), count(6), str(7), str(8), str(9), str(10), str(11), count(12), done)
        "update_part" -> updatePart(id(0), str(1), id(2), id(3), id(4), str(5), str(6), count(7), str(8), str(9), str(10), str(11), str(12), count(13), done)
        "adjust_part_quantity" -> adjustPartQuantity(id(0), int(1), str(2), done)
        "delete_part" -> deletePart(id(0), done)
        "create_project" -> createProject(str(0), id(1), str(2), str(3), done)
        "update_project" -> updateProject(id(0), str(1), id(2), str(3), str(4), done)
        "delete_project" -> deleteProject(id(0), done)
        "build_project" -> buildProject(id(0), done)
        "add_part_usage" -> addPartUsage(id(0), id(1), count(2), str(3), done)
        "update_part_usage" -> updatePartUsage(id(0), count(1), str(2), done)
        "remove_part_usage" -> removePartUsage(id(0), done)
        "consume_part_usage" -> consumePartUsage(id(0), count(1), done)
        "unconsume_part_usage" -> unconsumePartUsage(id(0), count(1), done)
        "create_purchase_order" -> createPurchaseOrder(id(0), str(1), str(2), str(3), str(4), str(5), done)
        "update_purchase_order" -> updatePurchaseOrder(id(0), id(1), str(2), str(3), str(4), flag(5), str(6), str(7), done)
        "delete_purchase_order" -> deletePurchaseOrder(id(0), done)
        "add_order_line" -> addOrderLine(id(0), id(1), count(2), str(3), str(4), money(5), done)
        "update_order_line" -> updateOrderLine(id(0), count(1), str(2), str(3), money(4), done)
        "remove_order_line" -> removeOrderLine(id(0), done)
        "receive_order_line" -> receiveOrderLine(id(0), count(1), done)
        "unreceive_order_line" -> unreceiveOrderLine(id(0), count(1), done)
        "receive_order" -> receiveOrder(id(0), done)
        "create_part_type" -> createPartType(str(0), id(1), str(2), int(3), done)
        "update_part_type" -> updatePartType(id(0), str(1), id(2), str(3), int(4), done)
        "delete_part_type" -> deletePartType(id(0), done)
        "create_location" -> createLocation(str(0), id(1), str(2), int(3), done)
        "update_location" -> updateLocation(id(0), str(1), id(2), str(3), int(4), done)
        "delete_location" -> deleteLocation(id(0), done)
        "create_manufacturer" -> createManufacturer(str(0), str(1), done)
        "update_manufacturer" -> updateManufacturer(id(0), str(1), str(2), done)
        "delete_manufacturer" -> deleteManufacturer(id(0), done)
        "create_supplier" -> createSupplier(str(0), str(1), done)
        "update_supplier" -> updateSupplier(id(0), str(1), str(2), done)
        "delete_supplier" -> deleteSupplier(id(0), done)
        "create_project_status" -> createProjectStatus(str(0), int(1), done)
        "update_project_status" -> updateProjectStatus(id(0), str(1), int(2), done)
        "delete_project_status" -> deleteProjectStatus(id(0), done)
        "claim_admin" -> claimAdmin(str(0), done)
        "set_editor" -> setEditor(who(0), str(1), flag(2), done)
        "remove_editor" -> removeEditor(who(0), done)
        else -> error("Unknown reducer $reducer")
    }
}

/**
 * Stops an edit form from overwriting a change made elsewhere since it was opened (another
 * device, the web UI or the CLI).
 */
fun Writer.requireUnchanged(table: String, id: Long, original: Any) {
    val now = current().row(table, id) ?: throw ServerException("This was deleted elsewhere. Close and reopen it.")
    if (now != original) {
        throw ServerException("This was changed elsewhere since you opened it. Close and reopen to see the new values.")
    }
}
