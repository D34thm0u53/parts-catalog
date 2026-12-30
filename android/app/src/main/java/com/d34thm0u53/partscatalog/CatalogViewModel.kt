package com.d34thm0u53.partscatalog

import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.clockworklabs.spacetimedb_kotlin_sdk.shared_client.TokenStore
import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.websocket.WebSockets
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/** Server, database and this device's token for that server. */
data class Settings(val host: String, val database: String, val token: String)

class CatalogViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val http = HttpClient(OkHttp) { install(WebSockets) }
    /** True while the app is on screen; the connection is closed otherwise. */
    private val foreground = MutableStateFlow(false)

    var settings by mutableStateOf(load())
        private set
    var snapshot by mutableStateOf<Snapshot?>(null)
        private set
    var link by mutableStateOf(LinkState())
        private set
    var access by mutableStateOf<Access?>(null)
        private set
    /** A change is being saved. */
    var busy by mutableStateOf(false)
        private set
    /** Why the last change failed. */
    var writeError by mutableStateOf<String?>(null)
    /** Open form dialogs show [writeError] themselves. */
    var openForms by mutableStateOf(0)
    /** One-off confirmation for the snackbar. */
    var message by mutableStateOf<String?>(null)

    private lateinit var live: LiveCatalog
    private var session: Job? = null

    init {
        start()
    }

    private fun tokenKey(host: String) = "token:${socketUrl(host).replaceFirst("ws", "http")}"

    private fun load(): Settings {
        val host = prefs.getString("host", null) ?: BuildConfig.STDB_HOST
        val database = prefs.getString("database", null) ?: BuildConfig.STDB_DB
        return Settings(host, database, prefs.getString(tokenKey(host), "").orEmpty())
    }

    private fun start() {
        session?.cancel()
        val host = settings.host
        val tokens = object : TokenStore {
            override suspend fun load() = prefs.getString(tokenKey(host), null)?.ifEmpty { null }
            override suspend fun save(token: String) {
                prefs.edit().putString(tokenKey(host), token).apply()
                if (settings.host == host && settings.token != token) settings = settings.copy(token = token)
            }
        }
        val catalog = LiveCatalog(getApplication<Application>().filesDir, host, settings.database, http, tokens)
        live = catalog
        session = viewModelScope.launch {
            launch { catalog.snapshot.collect { if (it != null) snapshot = it } }
            launch { catalog.link.collect { link = it } }
            launch { catalog.access.collect { access = it } }
            try {
                catalog.run(foreground)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                link = LinkState(connecting = false, error = e.message ?: e.javaClass.simpleName)
            }
        }
    }

    fun setForeground(active: Boolean) {
        foreground.value = active
    }

    /** Drops the connection and makes a new one now, skipping any retry delay. */
    fun reconnect() = start()

    /** Saves connection settings and switches to that database. A blank token means a new identity. */
    fun connect(host: String, database: String, token: String) {
        prefs.edit()
            .putString("host", host.trim())
            .putString("database", database.trim())
            .putString(tokenKey(host), token.trim())
            .apply()
        settings = load()
        snapshot = null
        access = null
        link = LinkState()
        start()
    }

    /**
     * Runs reducer calls over the live connection. [done] runs only if they all succeed;
     * otherwise [writeError] says why.
     */
    fun write(success: String? = null, done: (Catalog) -> Unit = {}, block: suspend (Writer) -> Unit) {
        if (busy) return
        busy = true
        writeError = null
        viewModelScope.launch {
            try {
                val writer = live.writer()
                block(writer)
                message = success
                // The server's reply arrives with the change, so this includes it.
                val after = writer.current()
                snapshot = Snapshot(after, System.currentTimeMillis())
                busy = false
                done(after)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                writeError = e.message ?: e.javaClass.simpleName
            } finally {
                busy = false
            }
        }
    }

    override fun onCleared() = http.close()
}
