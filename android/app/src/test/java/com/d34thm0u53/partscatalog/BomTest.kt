package com.d34thm0u53.partscatalog

import org.junit.Assert.assertEquals
import org.junit.Test

class BomTest {
    private fun part(id: Int, name: String, value: String = "", pkg: String = "", mpn: String = "") =
        mapOf<String, Any>("id" to id, "name" to name, "value" to value, "package" to pkg, "mpn" to mpn)

    private val catalog = Catalog(
        mapOf("part" to listOf(part(1, "Resistor A", "10k", "0805"), part(2, "Resistor B", "10k", "0603"), part(3, "2N2222", mpn = "2N2222A"))),
    )

    @Test fun lines() {
        val r = parseRequirements("3 ESP32-S3\n10x 2N2222 -- note\n2N2222\n# comment\n")
        assertEquals(listOf("ESP32-S3" to 3L, "2N2222" to 10L, "2N2222" to 1L), r.map { it.reference to it.quantity })
        assertEquals("note", r[1].notes)
    }

    @Test fun kicadCsv() {
        val r = parseRequirements("Reference,Value,Footprint,Qty\n\"R1,R2\",10k,Resistor_SMD:R_0805_2012Metric,2\n")
        assertEquals("10k 0805", r.single().reference)
        assertEquals(2, r.single().quantity)
        assertEquals("R1 R2", r.single().notes)
        assertEquals(1L, (catalog.matchRequirement(r.single()) as Match.Found).part.id)
    }

    @Test fun matching() {
        assertEquals(MatchedBy.Exact, (catalog.matchPart("2n2222a") as Match.Found).by)
        assertEquals(2, (catalog.matchPart("10k") as Match.Ambiguous).candidates.size)
        assertEquals(Match.Missing, catalog.matchPart("#9"))
    }
}
