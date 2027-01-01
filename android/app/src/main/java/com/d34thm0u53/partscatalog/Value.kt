package com.d34thm0u53.partscatalog

import kotlin.math.abs
import kotlin.math.max

// Electrical values as hobbyists write them ("10k", "4k7", "100nF", "0.1µ", "4R7", "1Meg").
// Same rules as web/src/value.ts and the CLI's value.rs.

data class Value(val number: Double, val unit: String?)

private val UNITS = listOf(
    "ohms" to "ohm", "ohm" to "ohm", "ω" to "ohm", "hz" to "Hz",
    "f" to "F", "h" to "H", "v" to "V", "a" to "A", "w" to "W",
)

private val MULTIPLIERS = mapOf(
    'p' to 1e-12, 'n' to 1e-9, 'u' to 1e-6, 'µ' to 1e-6, 'μ' to 1e-6, 'm' to 1e-3,
    'r' to 1.0, 'R' to 1.0, 'k' to 1e3, 'K' to 1e3, 'M' to 1e6, 'G' to 1e9,
)

/** Parses one value token, or null if it isn't clearly a value ("2N2222" isn't). */
fun parseValue(text: String): Value? {
    var s = text.filterNot { it.isWhitespace() }
    if (s.isEmpty() || !(s[0] in '0'..'9' || s[0] == '.')) return null
    var unit: String? = null
    val lower = s.lowercase()
    for ((suffix, name) in UNITS) {
        if (lower.endsWith(suffix) && s.length > suffix.length) {
            s = s.dropLast(suffix.length)
            unit = name
            break
        }
    }
    if (s.lowercase().endsWith("meg")) s = s.dropLast(3) + "M"
    if (unit == null && s.any { it == 'r' || it == 'R' }) unit = "ohm"

    val m = Regex("^([0-9]*\\.?[0-9]*)(.*)$").find(s) ?: return null
    val (num, rest) = m.destructured
    if (num.isEmpty() || num == ".") return null
    val n = if (rest.isEmpty()) {
        num.toDouble()
    } else {
        val factor = MULTIPLIERS[rest[0]] ?: return null
        val tail = rest.substring(1)
        if (tail.isEmpty()) {
            num.toDouble() * factor
        } else {
            // "4k7" = 4.7k: whole-number prefix, up to 3 digits after the multiplier.
            if ('.' in num || tail.length > 3 || !tail.all { it in '0'..'9' }) return null
            "$num.$tail".toDouble() * factor
        }
    }
    return if (n.isFinite()) Value(n, unit) else null
}

/** Same number (to about 6 significant digits) and no conflicting units. */
fun sameValue(a: Value, b: Value): Boolean {
    val close = if (a.number == 0.0 || b.number == 0.0) a.number == b.number
    else abs((a.number - b.number) / max(abs(a.number), abs(b.number))) < 1e-6
    return close && (a.unit == null || b.unit == null || a.unit == b.unit)
}
