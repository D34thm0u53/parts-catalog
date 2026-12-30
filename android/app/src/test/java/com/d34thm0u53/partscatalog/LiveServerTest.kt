package com.d34thm0u53.partscatalog

import java.io.File
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.TokenStore
import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.websocket.WebSockets
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/**
 * Runs every reducer the app uses against a real server, checking argument order and parsing.
 * Skipped unless STDB_TEST_HOST is set. It WRITES, so it only accepts a local address.
 */
class LiveServerTest {
    @Test fun everyReducer(): Unit = runBlocking {
        val host = System.getenv("STDB_TEST_HOST").orEmpty()
        assumeTrue("STDB_TEST_HOST not set", host.isNotEmpty())
        require(host.startsWith("http://127.0.0.1:") || host.startsWith("http://localhost:")) { "Local servers only" }
        val database = System.getenv("STDB_TEST_DB") ?: "parts-android-test"
        val http = HttpClient(OkHttp) { install(WebSockets) }
        var token: String? = null
        val tokens = object : TokenStore {
            override suspend fun load() = token
            override suspend fun save(token2: String) { token = token2 }
        }
        val dir = File(System.getProperty("java.io.tmpdir"), "parts-live-test-${System.nanoTime()}")
        val live = LiveCatalog(dir, host, database, http, tokens)
        val session = launch(Dispatchers.Default) { live.run(flowOf(true)) }
        assertTrue("never subscribed: ${live.link.value}", live.awaitReady())
        val api = live.writer()
        fun load() = api.current()
        val tag = System.currentTimeMillis().toString()

        api.call("create_part_type", "T$tag", 0, "d", 1)
        api.call("create_location", "L$tag", 0, "d", 1)
        api.call("create_manufacturer", "M$tag", "")
        api.call("create_supplier", "S$tag", "")
        api.call("create_project_status", "PS$tag", 9)
        var c = load()
        val type = c.types.byId.values.first { it.name == "T$tag" }
        val location = c.locations.byId.values.first { it.name == "L$tag" }
        val maker = c.manufacturers.first { it.name == "M$tag" }
        val supplier = c.suppliers.first { it.name == "S$tag" }
        val status = c.statuses.first { it.name == "PS$tag" }
        api.call("update_part_type", type.id, "T2$tag", 0, "e", 2)
        api.call("update_location", location.id, "L2$tag", 0, "e", 2)
        api.call("update_manufacturer", maker.id, "M2$tag", "https://x.test")
        api.call("update_supplier", supplier.id, "S2$tag", "https://x.test")
        api.call("update_project_status", status.id, "PS2$tag", 8)

        api.call("create_part", "P$tag", type.id, maker.id, location.id, "MPN", "desc", 10, "", "n", "4k7", "0805", "", 2)
        api.call("create_project", "PR$tag", status.id, "d", "")
        c = load()
        val part = c.parts.first { it.name == "P$tag" }
        val project = c.projects.first { it.name == "PR$tag" }
        assertEquals("L2$tag", c.locationPath(part))
        assertEquals("0805", part.pkg)
        assertEquals(2, part.minQuantity)
        api.call("update_part", part.id, "P$tag", type.id, maker.id, location.id, "MPN", "desc2", 10, "", "n", "4k7", "0805", "", 3)
        api.call("adjust_part_quantity", part.id, -1, "lost one")
        api.call("update_project", project.id, "PR$tag", status.id, "d2", "https://x.test")

        api.call("add_part_usage", part.id, project.id, 4, "u")
        val usage = load().usagesOfProject(project.id).single()
        api.call("update_part_usage", usage.id, 5, "u2")
        api.call("consume_part_usage", usage.id, 2)
        api.call("unconsume_part_usage", usage.id, 1)
        api.call("build_project", project.id)
        c = load()
        assertEquals(5, c.usagesOfProject(project.id).single().consumed)
        assertEquals(4, c.partById.getValue(part.id).owned)
        assertEquals("built", c.movements(part.id).first().reason)

        api.call("create_purchase_order", supplier.id, "R$tag", "2026-12-29", "", "", "AUD")
        val order = load().orders.first { it.ref == "R$tag" }
        api.call("update_purchase_order", order.id, supplier.id, "R$tag", "2026-12-29", "2027-01-05", false, "note", "AUD")
        api.call("add_order_line", order.id, part.id, 6, "SKU", "", 0.25)
        val line = load().linesOfOrder(order.id).single()
        api.call("update_order_line", line.id, 7, "SKU2", "ln", 0.5)
        api.call("receive_order_line", line.id, 2)
        api.call("unreceive_order_line", line.id, 1)
        api.call("receive_order", order.id)
        c = load()
        assertEquals(OrderStatus.Received, c.orderStatus(c.orderById.getValue(order.id)))
        assertEquals(11, c.partById.getValue(part.id).owned)
        assertEquals(3.5, c.orderTotal(c.orderById.getValue(order.id))!!, 1e-9)

        // Server rules come back as readable errors.
        val error = assertThrows(ServerException::class.java) { runBlocking { api.call("create_supplier", "S2$tag", "") } }
        assertEquals("A supplier named \"S2$tag\" already exists", error.message)

        api.call("delete_purchase_order", order.id)
        api.call("create_purchase_order", supplier.id, "E$tag", "2026-12-29", "", "", "")
        val empty = load().orders.first { it.ref == "E$tag" }
        api.call("add_order_line", empty.id, part.id, 1, "", "", 0.0)
        api.call("remove_order_line", load().linesOfOrder(empty.id).single().id)
        api.call("delete_purchase_order", empty.id)
        api.call("unconsume_part_usage", load().usagesOfProject(project.id).single().id, 5)
        api.call("remove_part_usage", load().usagesOfProject(project.id).single().id)
        api.call("add_part_usage", part.id, load().projects.first { it.id == project.id }.id, 1, "")
        api.call("remove_part_usage", load().usagesOfProject(project.id).single().id)
        api.call("delete_project", project.id)
        api.call("delete_part", part.id)
        api.call("delete_part_type", type.id)
        api.call("delete_location", location.id)
        api.call("delete_manufacturer", maker.id)
        api.call("delete_supplier", supplier.id)
        api.call("delete_project_status", status.id)

        // Settings › Access reads its own role; identities are passed as hex.
        assertEquals("editor", withTimeout(10_000) { live.access.first { it != null } }!!.role)
        val denied = assertThrows(ServerException::class.java) {
            runBlocking { api.call("set_editor", "0".repeat(63) + "1", "me", false) }
        }
        assertTrue(denied.message.orEmpty(), "admin" in denied.message.orEmpty().lowercase())

        // A change made by someone else arrives without asking: this is the point of subscribing.
        val other = LiveCatalog(File(dir, "other"), host, database, http, object : TokenStore {
            override suspend fun load(): String? = null
            override suspend fun save(token: String) = Unit
        })
        val otherSession = launch(Dispatchers.Default) { other.run(flowOf(true)) }
        assertTrue(other.awaitReady())
        other.writer().call("create_supplier", "Remote$tag", "")
        val seen = withTimeout(10_000) {
            live.snapshot.first { snap -> snap?.catalog?.suppliers?.any { it.name == "Remote$tag" } == true }
        }!!
        api.call("delete_supplier", seen.catalog.suppliers.first { it.name == "Remote$tag" }.id)

        otherSession.cancelAndJoin()
        session.cancelAndJoin()
        http.close()
        dir.deleteRecursively()
        Unit
    }
}
