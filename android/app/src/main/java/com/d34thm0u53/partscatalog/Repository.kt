package com.d34thm0u53.partscatalog

import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class Snapshot(val catalog: Catalog, val fetchedAt: Long)

/** Reads the catalog over SpacetimeDB's HTTP SQL API. Only ever runs SELECTs. */
class Repository(cacheDir: File) {
    private val cache = File(cacheDir, "catalog.json")

    /** The last successful download, or null if there is none or it can't be read. */
    suspend fun cached(): Snapshot? = withContext(Dispatchers.IO) {
        runCatching { Snapshot(Catalog.fromResponses(JSONObject(cache.readText())), cache.lastModified()) }.getOrNull()
    }

    suspend fun fetch(): Snapshot = withContext(Dispatchers.IO) {
        val responses = coroutineScope {
            TABLES.map { async { it to query("SELECT * FROM $it") } }.awaitAll()
        }
        val json = JSONObject(responses.toMap())
        val catalog = Catalog.fromResponses(json)
        val tmp = File(cache.path + ".tmp")
        tmp.writeText(json.toString())
        tmp.renameTo(cache)
        Snapshot(catalog, System.currentTimeMillis())
    }

    private fun query(sql: String): String {
        val url = URL("${BuildConfig.STDB_HOST}/v1/database/${BuildConfig.STDB_DB}/sql")
        val conn = url.openConnection() as HttpURLConnection
        try {
            conn.requestMethod = "POST"
            conn.connectTimeout = 10_000
            conn.readTimeout = 20_000
            conn.doOutput = true
            conn.outputStream.use { it.write(sql.toByteArray()) }
            val code = conn.responseCode
            if (code != 200) throw IOException("Server returned HTTP $code")
            return conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }
}
