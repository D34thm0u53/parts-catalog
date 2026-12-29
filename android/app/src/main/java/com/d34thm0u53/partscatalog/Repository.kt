package com.d34thm0u53.partscatalog

import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import org.json.JSONObject

data class Snapshot(val catalog: Catalog, val fetchedAt: Long)

/** Downloads the catalog from one database and keeps an offline copy of it. */
class Repository(private val cacheDir: File, val api: Api) {
    private val cache = File(cacheDir, "catalog-${"${httpBase(api.host)}/${api.database}".hashCode()}.json")

    /** The last successful download, or null if there is none or it can't be read. */
    suspend fun cached(): Snapshot? = withContext(Dispatchers.IO) {
        runCatching { Snapshot(Catalog.fromResponses(JSONObject(cache.readText())), cache.lastModified()) }.getOrNull()
    }

    suspend fun fetch(): Snapshot = withContext(Dispatchers.IO) {
        val responses = coroutineScope {
            TABLES.map { async { it to api.sql("SELECT * FROM $it") } }.awaitAll()
        }
        val json = JSONObject(responses.toMap())
        val catalog = Catalog.fromResponses(json)
        cacheDir.mkdirs()
        val tmp = File(cache.path + ".tmp")
        tmp.writeText(json.toString())
        tmp.renameTo(cache)
        Snapshot(catalog, System.currentTimeMillis())
    }
}
