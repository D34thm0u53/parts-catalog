package com.d34thm0u53.partscatalog

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import org.json.JSONArray
import org.json.JSONObject

/** A rule the server rejected a change with; the message is meant for the user. */
class ServerException(message: String) : IOException(message)

data class Login(val identity: String, val token: String)

/** The web UI's ws:// and wss:// addresses work too. */
fun httpBase(host: String): String {
    val h = host.trim().trimEnd('/')
    return when {
        h.startsWith("ws://") -> "http://" + h.removePrefix("ws://")
        h.startsWith("wss://") -> "https://" + h.removePrefix("wss://")
        "://" in h -> h
        else -> "https://$h"
    }
}

private fun post(url: String, body: String?, token: String?): String {
    val conn = URL(url).openConnection() as HttpURLConnection
    try {
        conn.requestMethod = "POST"
        conn.connectTimeout = 10_000
        conn.readTimeout = 20_000
        if (!token.isNullOrEmpty()) conn.setRequestProperty("Authorization", "Bearer $token")
        if (body != null) {
            conn.doOutput = true
            conn.setRequestProperty("Content-Type", "application/json")
            val bytes = body.toByteArray()
            // Streaming mode stops the stack silently re-sending a change if a connection drops.
            conn.setFixedLengthStreamingMode(bytes.size)
            conn.outputStream.use { it.write(bytes) }
        }
        val code = conn.responseCode
        if (code == 200) return conn.inputStream.bufferedReader().use { it.readText() }
        val message = conn.errorStream?.bufferedReader()?.use { it.readText() }.orEmpty().trim().take(300)
        // 530 is a reducer returning an error.
        if (code == 530 && message.isNotEmpty()) throw ServerException(message)
        throw IOException("Server returned HTTP $code $message".trim())
    } finally {
        conn.disconnect()
    }
}

/** SpacetimeDB's HTTP API for one database. Blocking: call off the main thread. */
class Api(val host: String, val database: String, private val token: String?) {
    private fun url(path: String) = "${httpBase(host)}/v1/database/$database/$path"

    fun sql(query: String): String = post(url("sql"), query, token)

    /** Calls a reducer with positional arguments, in the order the server declares them. */
    fun call(reducer: String, vararg args: Any) {
        val json = JSONArray()
        args.forEach(json::put)
        post(url("call/$reducer"), json.toString(), token)
    }

    companion object {
        /** A new anonymous identity, like the one a browser gets on first visit. */
        fun newLogin(host: String): Login {
            val json = JSONObject(post("${httpBase(host)}/v1/identity", null, null))
            return Login(json.getString("identity"), json.getString("token"))
        }
    }
}
