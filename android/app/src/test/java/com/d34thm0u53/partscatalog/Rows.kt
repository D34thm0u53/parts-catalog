package com.d34thm0u53.partscatalog

import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.type.Timestamp

private val T0 = Timestamp.UNIX_EPOCH

fun partRow(id: Int, name: String, qty: Int = 0, value: String = "", pkg: String = "", mpn: String = "", min: Int = 0, location: Int = 0) =
    module_bindings.Part(
        id.toULong(), name, 0uL, 0uL, location.toULong(), mpn, "", qty.toUInt(), "", "", T0, T0, value, pkg, "", min.toUInt(),
    )
