package com.d34thm0u53.partscatalog

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CatalogTest {
    private fun part(id: Int, name: String, qty: Int, value: String = "", min: Int = 0, location: Int = 0) = mapOf<String, Any>(
        "id" to id, "name" to name, "quantity" to qty, "value" to value, "min_quantity" to min, "location_id" to location,
    )

    private val catalog = Catalog(
        mapOf(
            "part" to listOf(part(1, "Resistor", 10, "4.7kΩ", min = 8, location = 2), part(2, "ESP32 board", 1)),
            "location" to listOf(
                mapOf("id" to 1, "name" to "Shelf A", "parent_id" to 0),
                mapOf("id" to 2, "name" to "Bin 3", "parent_id" to 1),
            ),
            "part_usage" to listOf(mapOf("part_id" to 1, "project_id" to 1, "quantity" to 6, "consumed" to 1)),
            "purchase_order" to listOf(mapOf("id" to 1, "cancelled" to false), mapOf("id" to 2, "cancelled" to true)),
            "order_line" to listOf(
                mapOf("purchase_order_id" to 1, "part_id" to 1, "quantity" to 3, "received" to 1),
                mapOf("purchase_order_id" to 2, "part_id" to 1, "quantity" to 50, "received" to 0),
            ),
        ),
    )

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

    @Test fun rowsAreKeyedByColumnName() {
        val json = """[{"schema":{"elements":[{"name":{"some":"id"}},{"name":{"some":"name"}}]},"rows":[[7,"LED"]]}]"""
        assertEquals("LED", parseRows(json).single()["name"])
    }

    @Test fun namesSortNaturally() {
        assertTrue(naturalCompare("Bin 2", "bin 10") < 0)
    }
}
