package com.d34thm0u53.partscatalog

import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.toMutableStateList
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/**
 * Screens are strings so the back stack survives the process being killed: a tab name, or
 * "part/12", "project/3", "order/7", or a page under More.
 */
class Nav(private val stack: MutableList<String>) {
    val screen get() = stack.last()
    val canGoBack get() = stack.size > 1
    fun open(screen: String) { if (stack.lastOrNull() != screen) stack.add(screen) }
    fun back() { if (stack.size > 1) stack.removeAt(stack.lastIndex) }
    fun tab(name: String) { stack.clear(); stack.add(name) }
}

private val TABS = listOf("parts" to "Parts", "projects" to "Projects", "orders" to "Orders", "buy" to "Buy", "more" to "More")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App(model: CatalogViewModel) {
    val stack = rememberSaveable(saver = listSaver({ it.toList() }, { it.toMutableStateList() })) {
        mutableListOf("parts").toMutableStateList()
    }
    val nav = remember(stack) { Nav(stack) }
    val screens = rememberSaveableStateHolder()
    val snackbar = remember { SnackbarHostState() }
    BackHandler(enabled = nav.canGoBack) { nav.back() }

    LaunchedEffect(model.message) {
        model.message?.let {
            model.message = null
            snackbar.showSnackbar(it)
        }
    }

    val catalog = model.snapshot?.catalog
    val kind = nav.screen.substringBefore('/')
    val id = nav.screen.substringAfter('/', "0").toLongOrNull() ?: 0L
    val title = when (kind) {
        "part" -> catalog?.partById?.get(id)?.name ?: "Part"
        "project" -> catalog?.projectById?.get(id)?.name ?: "Project"
        "order" -> catalog?.orderById?.get(id)?.let(catalog::orderLabel) ?: "Order"
        else -> PAGES[kind].orEmpty()
    }

    Scaffold(
        topBar = {
            // Tabs are labelled by the bottom bar; other screens need a title and a way back.
            if (TABS.none { it.first == kind }) TopAppBar(
                title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = { if (nav.canGoBack) TextButton(onClick = nav::back) { Text("Back") } },
            )
        },
        bottomBar = {
            if (TABS.any { it.first == kind }) TabBar(kind, nav)
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            Status(model)
            if (model.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            PullToRefreshBox(isRefreshing = false, onRefresh = model::reconnect, Modifier.fillMaxSize()) {
                screens.SaveableStateProvider(nav.screen) {
                    when {
                        // Settings must work without data, to fix a wrong server address.
                        kind == "settings" -> SettingsScreen(model)
                        catalog == null -> LazyColumn(Modifier.fillMaxSize()) {
                            item {
                                Note(if (model.link.connecting) "Connecting…" else "No data. Pull down to retry, or check Settings.")
                                TextButton(onClick = { nav.open("settings") }) { Text("Settings") }
                            }
                        }
                        else -> Screen(model, catalog, nav, kind, id)
                    }
                }
            }
        }
    }

    // Changes made with a button rather than a form report failures here.
    if (model.openForms == 0) model.writeError?.let {
        AlertDialog(
            onDismissRequest = { model.writeError = null },
            text = { Text(it) },
            confirmButton = { TextButton(onClick = { model.writeError = null }) { Text("OK") } },
        )
    }
}

@Composable
private fun TabBar(selected: String, nav: Nav) {
    val color = MaterialTheme.colorScheme.surfaceContainer
    // The surface runs to the screen edge; the tabs stay above the system navigation bar.
    Surface(color = color) {
        PrimaryTabRow(
            selectedTabIndex = TABS.indexOfFirst { it.first == selected },
            modifier = Modifier.navigationBarsPadding(),
            containerColor = color,
        ) {
            TABS.forEach { (key, label) ->
                // The content slot has no side padding, so five labels fit across a phone.
                Tab(selected = key == selected, onClick = { nav.tab(key) }) {
                    Text(label, Modifier.padding(vertical = 18.dp), maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelLarge)
                }
            }
        }
    }
}

@Composable
private fun Screen(model: CatalogViewModel, catalog: Catalog, nav: Nav, kind: String, id: Long) {
    when (kind) {
        "parts" -> PartsScreen(model, catalog, nav)
        "part" -> PartScreen(model, catalog, nav, id)
        "projects" -> ProjectsScreen(model, catalog, nav)
        "project" -> ProjectScreen(model, catalog, nav, id)
        "orders" -> OrdersScreen(model, catalog, nav)
        "order" -> OrderScreen(model, catalog, nav, id)
        "buy" -> BuyScreen(model, catalog, nav)
        "more" -> MoreScreen(model, catalog, nav)
        "types" -> TreeScreen(model, catalog.types, "type", "part_type") { t -> catalog.parts.count { it.typeId == t } }
        "locations" -> TreeScreen(model, catalog.locations, "location", "location") { l -> catalog.parts.count { it.locationId == l } }
        "manufacturers" -> LookupScreen(model, catalog.manufacturers, "manufacturer", "manufacturer", false) { m ->
            catalog.parts.count { it.manufacturerId == m }
        }
        "statuses" -> LookupScreen(model, catalog.statuses, "status", "project_status", true) { s ->
            catalog.projects.count { it.statusId == s }
        }
        "suppliers" -> LookupScreen(model, catalog.suppliers, "supplier", "supplier", false) { s ->
            catalog.orders.count { it.supplierId == s }
        }
    }
}

@Composable
private fun Status(model: CatalogViewModel) {
    val age = model.snapshot?.let { DateUtils.getRelativeTimeSpanString(it.fetchedAt).toString() }
    val link = model.link
    val text = when {
        link.live -> "Live"
        link.error != null && age != null -> "Offline copy from $age. ${link.error}"
        link.error != null -> link.error
        link.connecting && age != null -> "Connecting… showing the copy from $age"
        age != null -> "Offline copy from $age"
        else -> return
    }
    Text(
        text,
        Modifier.padding(horizontal = 16.dp),
        style = MaterialTheme.typography.labelSmall,
        color = if (link.error != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
    )
}
