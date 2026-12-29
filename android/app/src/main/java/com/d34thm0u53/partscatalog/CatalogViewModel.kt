package com.d34thm0u53.partscatalog

import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Server, database and this device's token for that server. */
data class Settings(val host: String, val database: String, val token: String)

data class Editor(val identity: String, val name: String, val admin: Boolean)

/** This device's access, and the editor list (which the server only sends to admins). */
data class Access(val role: String, val unclaimed: Boolean, val editors: List<Editor>)

class CatalogViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = app.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var settings by mutableStateOf(load())
        private set
    var snapshot by mutableStateOf<Snapshot?>(null)
        private set
    var loading by mutableStateOf(false)
        private set
    /** Why the last refresh failed. */
    var error by mutableStateOf<String?>(null)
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
    var access by mutableStateOf<Access?>(null)
        private set

    private var repository = repositoryFor(settings)
    private var refreshing: Job? = null

    init {
        viewModelScope.launch {
            snapshot = repository.cached()
            refresh()
        }
    }

    private fun load(): Settings {
        val host = prefs.getString("host", null) ?: BuildConfig.STDB_HOST
        val database = prefs.getString("database", null) ?: BuildConfig.STDB_DB
        return Settings(host, database, prefs.getString("token:${httpBase(host)}", "").orEmpty())
    }

    private fun repositoryFor(s: Settings) =
        Repository(getApplication<Application>().filesDir, Api(s.host, s.database, s.token.ifEmpty { null }))

    /** Saves connection settings and switches to that database. A blank token means a new identity. */
    fun connect(host: String, database: String, token: String) {
        prefs.edit()
            .putString("host", host.trim())
            .putString("database", database.trim())
            .putString("token:${httpBase(host)}", token.trim())
            .apply()
        refreshing?.cancel()
        loading = false
        settings = load()
        repository = repositoryFor(settings)
        snapshot = null
        access = null
        error = null
        viewModelScope.launch {
            snapshot = repository.cached()
            refresh()
        }
    }

    fun refresh() {
        if (loading) return
        loading = true
        val repo = repository
        refreshing = viewModelScope.launch {
            try {
                snapshot = repo.fetch()
                error = null
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = describe(e)
            } finally {
                if (repo === repository) loading = false
            }
        }
    }

    private fun describe(e: Exception) = e.message ?: e.javaClass.simpleName

    /** An API carrying this device's identity, creating one on the first change. */
    private suspend fun writer(): Api {
        if (settings.token.isEmpty()) {
            val login = withContext(Dispatchers.IO) { Api.newLogin(settings.host) }
            prefs.edit().putString("token:${httpBase(settings.host)}", login.token).apply()
            settings = settings.copy(token = login.token)
            repository = repositoryFor(settings)
        }
        return repository.api
    }

    /**
     * Runs reducer calls off the main thread, then reloads the catalog. [done] runs only if they
     * all succeed; otherwise [writeError] says why.
     */
    fun write(success: String? = null, done: (Catalog) -> Unit = {}, block: (Api) -> Unit) {
        if (busy) return
        busy = true
        writeError = null
        viewModelScope.launch {
            var ok = false
            try {
                val api = writer()
                withContext(Dispatchers.IO) { block(api) }
                ok = true
                message = success
            } catch (e: CancellationException) {
                throw e
            } catch (e: IOException) {
                writeError = describe(e)
            } catch (e: Exception) {
                writeError = "Failed: ${describe(e)}"
            }
            // Reload even after a failure: earlier calls in a batch may have applied.
            try {
                refreshing?.cancel()
                loading = false
                snapshot = repository.fetch()
                error = null
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = describe(e)
                if (ok) message = "Saved, but couldn't reload. Refresh before changing anything else."
            }
            busy = false
            if (ok) snapshot?.let { done(it.catalog) }
        }
    }

    fun loadAccess() {
        viewModelScope.launch {
            try {
                val api = writer()
                access = withContext(Dispatchers.IO) {
                    val mine = parseRows(api.sql("SELECT * FROM my_access")).firstOrNull()
                    val editors = parseRows(api.sql("SELECT * FROM editor_list"))
                        .map { Editor(it.identity("identity"), it.str("name"), it.flag("admin")) }
                    Access(mine?.str("role") ?: "read-only", mine?.flag("unclaimed") ?: false, editors)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                writeError = describe(e)
            }
        }
    }
}

/**
 * Stops an edit form from overwriting a change made elsewhere since it was opened (another
 * device, the web UI or the CLI).
 */
fun Api.requireUnchanged(table: String, id: Long, original: Row) {
    val now = parseRows(sql("SELECT * FROM $table WHERE id = $id")).firstOrNull()
    if (now == null) throw ServerException("This was deleted elsewhere. Close and reopen it.")
    if (fingerprint(now) != fingerprint(original)) {
        throw ServerException("This was changed elsewhere since you opened it. Close and reopen to see the new values.")
    }
}
