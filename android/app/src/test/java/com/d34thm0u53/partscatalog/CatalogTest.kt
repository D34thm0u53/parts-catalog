package com.d34thm0u53.partscatalog

import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.type.Timestamp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CatalogTest {
    private val t0 = Timestamp.UNIX_EPOCH

    private val tables = Tables(
        parts = listOf(partRow(1, "Resistor", 10, "4.7kΩ", min = 8, location = 2), partRow(2, "ESP32 board", 1)),
        locations = listOf(
            module_bindings.Location(1uL, "Shelf A", 0uL, "", 0),
            module_bindings.Location(2uL, "Bin 3", 1uL, "", 0),
        ),
        usages = listOf(module_bindings.PartUsage(1uL, 1uL, 1uL, 6u, "", 1u)),
        orders = listOf(
            module_bindings.PurchaseOrder(1uL, 1uL, "", "2026-12-01", "", false, "", t0, t0, ""),
            module_bindings.PurchaseOrder(2uL, 1uL, "", "2026-12-01", "", true, "", t0, t0, ""),
        ),
        lines = listOf(
            module_bindings.OrderLine(1uL, 1uL, 1uL, 3u, 1u, "", "", 0.0),
            module_bindings.OrderLine(2uL, 2uL, 1uL, 50u, 0u, "", "", 0.0),
        ),
    )
    private val catalog = Catalog(tables)

    @Test fun offlineCopyRoundTrips() {
        assertEquals(tables, tablesFromBytes(tables.toBytes()))
    }

    @Test fun stockFollowsTheWebRules() {
        val p = catalog.partById.getValue(1)
        assertEquals(5, catalog.available(p))
        assertEquals(2, catalog.onOrder(p))
        assertTrue(catalog.isLow(p))
        assertEquals("Shelf A › Bin 3", catalog.locationPath(p))
    }

    @Test fun searchMatchesValuesAndRanksNameHits() {
        assertEquals(listOf(1L), catalog.search("4k7").map { it.id })
        assertEquals(listOf(2L, 1L), catalog.search("esp32 4700").map { it.id })
        assertTrue(catalog.search("nothing").isEmpty())
    }

    @Test fun values() {
        assertTrue(sameValue(parseValue("100n")!!, parseValue("0.1uF")!!))
        assertTrue(sameValue(parseValue("1Meg")!!, parseValue("1000k")!!))
        assertNull(parseValue("2N2222"))
    }

    @Test fun namesSortNaturally() {
        assertTrue(naturalCompare("Bin 2", "bin 10") < 0)
    }
}
