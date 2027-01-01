package com.d34thm0u53.partscatalog

import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.ConnectionSession
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.DbConnection
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.ReconnectPolicy
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.SessionState
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.TokenStore
import io.ktor.client.HttpClient
import java.io.File
import java.io.IOException
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import module_bindings.db
import module_bindings.withModuleBindings

data class Snapshot(val catalog: Catalog, val fetchedAt: Long)

data class Editor(val identity: String, val name: String, val admin: Boolean)

/** This device's access, and the editor list (which the server only sends to admins). */
data class Access(val role: String, val unclaimed: Boolean, val editors: List<Editor>)

data class LinkState(val live: Boolean = false, val connecting: Boolean = true, val error: String? = null)

private val SUBSCRIPTIONS = listOf(
    "part", "part_type", "location", "manufacturer", "project", "project_status", "part_usage",
    "supplier", "purchase_order", "order_line", "stock_movement", "my_access", "editor_list",
).map { "SELECT * FROM $it" }

/**
 * A subscription to one database. While [run] is active, [snapshot] follows every change made by
 * anyone. It also keeps an offline copy of the last state seen.
 */
class LiveCatalog(
    private val cacheDir: File,
    private val host: String,
    private val database: String,
    private val http: HttpClient,
    private val tokens: TokenStore,
) {
    private val cache = File(cacheDir, "catalog-${"${socketUrl(host)}/$database".hashCode()}.bin")

    private val mutableSnapshot = MutableStateFlow<Snapshot?>(null)
    val snapshot: StateFlow<Snapshot?> = mutableSnapshot.asStateFlow()
    private val mutableLink = MutableStateFlow(LinkState())
    val link: StateFlow<LinkState> = mutableLink.asStateFlow()
    private val mutableAccess = MutableStateFlow<Access?>(null)
    val access: StateFlow<Access?> = mutableAccess.asStateFlow()

    /** The connection whose subscription has been applied, so its cache is complete. */
    private val ready = MutableStateFlow<DbConnection?>(null)
    private val changes = Channel<Unit>(Channel.CONFLATED)

    fun writer() = ready.value?.takeIf { it.isActive }?.let(::Writer)
        ?: throw IOException("Not connected. Changes need a live connection.")

    /** Waits for the subscription, for tests and callers that need complete data. */
    suspend fun awaitReady(): Boolean = withTimeoutOrNull(20.seconds) { ready.first { it != null } } != null

    /** Stays connected while [foreground] is true, retrying with backoff. Cancel to stop. */
    suspend fun run(foreground: Flow<Boolean>) = coroutineScope {
        if (mutableSnapshot.value == null) {
            withContext(Dispatchers.IO) {
                runCatching { Snapshot(Catalog(tablesFromBytes(cache.readBytes())), cache.lastModified()) }.getOrNull()
            }?.let { mutableSnapshot.value = it }
        }
        val session = ConnectionSession(
            tokenStore = tokens,
            policy = ReconnectPolicy(maxRetries = Int.MAX_VALUE, maxDelay = 15.seconds, connectTimeout = 15.seconds),
            builder = {
                DbConnection.Builder()
                    .withHttpClient(http)
                    .withUri(socketUrl(host))
                    .withDatabaseName(database)
                    .withModuleBindings()
            },
            onConnected = ::subscribe,
        )
        launch { publish() }
        launch {
            session.state.collect { state ->
                if (state !is SessionState.Connected) ready.value = null
                mutableLink.value = when (state) {
                    is SessionState.Connected -> LinkState(live = ready.value != null, connecting = ready.value == null)
                    SessionState.Connecting -> LinkState(error = mutableLink.value.error)
                    is SessionState.Retrying -> LinkState(connecting = false, error = describe(state.cause))
                    is SessionState.Failed -> LinkState(connecting = false, error = describe(state.cause))
                    SessionState.Paused, SessionState.Stopped -> LinkState(connecting = false)
                }
            }
        }
        session.run(foreground)
    }

    private fun describe(e: Throwable) = e.message ?: e.javaClass.simpleName

    private fun subscribe(conn: DbConnection) {
        fun changed() {
            changes.trySend(Unit)
        }
        with(conn.db) {
            listOf(part, partType, location, manufacturer, project, projectStatus, partUsage, supplier, purchaseOrder, orderLine)
                .forEach { table ->
                    table.onInsert { _, _ -> changed() }
                    table.onDelete { _, _ -> changed() }
                }
            part.onUpdate { _, _, _ -> changed() }
            partType.onUpdate { _, _, _ -> changed() }
            location.onUpdate { _, _, _ -> changed() }
            manufacturer.onUpdate { _, _, _ -> changed() }
            project.onUpdate { _, _, _ -> changed() }
            projectStatus.onUpdate { _, _, _ -> changed() }
            partUsage.onUpdate { _, _, _ -> changed() }
            supplier.onUpdate { _, _, _ -> changed() }
            purchaseOrder.onUpdate { _, _, _ -> changed() }
            orderLine.onUpdate { _, _, _ -> changed() }
            stockMovement.onInsert { _, _ -> changed() }
            stockMovement.onDelete { _, _ -> changed() }
            myAccess.onInsert { _, _ -> changed() }
            myAccess.onDelete { _, _ -> changed() }
            editorList.onInsert { _, _ -> changed() }
            editorList.onDelete { _, _ -> changed() }
        }
        conn.subscriptionBuilder()
            .onApplied {
                ready.value = conn
                mutableLink.value = LinkState(live = true, connecting = false)
                changed()
            }
            .onError { _, error -> mutableLink.value = LinkState(connecting = false, error = "Subscription failed: $error") }
            .subscribe(SUBSCRIPTIONS)
    }

    /** Turns bursts of row changes into one new snapshot each. */
    private suspend fun publish() {
        for (signal in changes) {
            delay(60)
            val conn = ready.value ?: continue
            withContext(Dispatchers.Default) {
                val tables = conn.tables()
                val mine = conn.db.myAccess.all().firstOrNull()
                val editors = conn.db.editorList.all().map { Editor(it.identity.toHexString(), it.name, it.admin) }
                // A disconnect empties the cache: don't replace good data with nothing.
                if (!conn.isActive) return@withContext
                mutableSnapshot.value = Snapshot(Catalog(tables), System.currentTimeMillis())
                mutableAccess.value = Access(mine?.role ?: "read-only", mine?.unclaimed ?: false, editors)
                withContext(Dispatchers.IO) {
                    runCatching {
                        cacheDir.mkdirs()
                        val tmp = File(cache.path + ".tmp")
                        tmp.writeBytes(tables.toBytes())
                        tmp.renameTo(cache)
                    }
                }
            }
        }
    }
}
