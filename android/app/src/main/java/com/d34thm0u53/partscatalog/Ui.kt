package com.d34thm0u53.partscatalog

import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

private enum class StockFilter(val label: String) { All("All"), InStock("In stock"), Low("Low") }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App(model: CatalogViewModel) {
    var tab by rememberSaveable { mutableStateOf(0) }
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf(StockFilter.All) }
    // 0 = nothing open. A part opened from a project sits on top of it, so Back returns there.
    var partId by rememberSaveable { mutableStateOf(0L) }
    var projectId by rememberSaveable { mutableStateOf(0L) }

    val catalog = model.snapshot?.catalog
    val part = catalog?.partById?.get(partId)
    val project = catalog?.projectById?.get(projectId)
    val back = { if (part != null) partId = 0L else projectId = 0L }
    BackHandler(enabled = part != null || project != null) { back() }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(part?.name ?: project?.name ?: "Parts", maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = { if (part != null || project != null) TextButton(onClick = back) { Text("Back") } },
                actions = { TextButton(onClick = model::refresh, enabled = !model.loading) { Text("Refresh") } },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            Status(model)
            PullToRefreshBox(isRefreshing = model.loading, onRefresh = model::refresh, Modifier.fillMaxSize()) {
                when {
                    catalog == null -> LazyColumn(Modifier.fillMaxSize()) {
                        item { Note(if (model.loading) "Loading catalog…" else "No data yet. Pull down to retry.") }
                    }
                    part != null -> PartDetail(catalog, part)
                    project != null -> ProjectDetail(catalog, project) { partId = it }
                    else -> Column {
                        PrimaryTabRow(selectedTabIndex = tab) {
                            listOf("Parts", "Projects").forEachIndexed { i, name ->
                                Tab(selected = tab == i, onClick = { tab = i }, text = { Text(name) })
                            }
                        }
                        if (tab == 0) {
                            PartList(catalog, query, filter, { query = it }, { filter = it }) { partId = it }
                        } else {
                            ProjectList(catalog) { projectId = it }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Status(model: CatalogViewModel) {
    val age = model.snapshot?.let { DateUtils.getRelativeTimeSpanString(it.fetchedAt).toString() }
    val error = model.error
    val text = when {
        error != null && age != null -> "Offline copy from $age. $error"
        error != null -> error
        age != null -> "Updated $age"
        else -> return
    }
    Text(
        text,
        Modifier.padding(horizontal = 16.dp),
        style = MaterialTheme.typography.labelSmall,
        color = if (error != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun Note(text: String) = Text(text, Modifier.padding(16.dp))

@Composable
private fun Heading(text: String) = Text(
    text,
    Modifier.padding(start = 16.dp, top = 20.dp, end = 16.dp, bottom = 4.dp),
    style = MaterialTheme.typography.titleSmall,
    color = MaterialTheme.colorScheme.primary,
)

/** One part in a list: name and location on the left, [trailing] on the right. */
@Composable
private fun PartRow(name: String, detail: String, trailing: String, warn: Boolean, onClick: () -> Unit) {
    ListItem(
        headlineContent = { Text(name) },
        supportingContent = { Text(detail) },
        trailingContent = {
            Text(
                trailing,
                style = MaterialTheme.typography.titleMedium,
                color = if (warn) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
            )
        },
        modifier = Modifier.clickable(onClick = onClick),
    )
    HorizontalDivider()
}

@Composable
private fun PartList(
    catalog: Catalog,
    query: String,
    filter: StockFilter,
    onQuery: (String) -> Unit,
    onFilter: (StockFilter) -> Unit,
    onPart: (Long) -> Unit,
) {
    val parts = remember(catalog, query, filter) {
        catalog.search(query).filter {
            when (filter) {
                StockFilter.All -> true
                StockFilter.InStock -> catalog.available(it) > 0
                StockFilter.Low -> catalog.isLow(it)
            }
        }
    }
    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            query,
            onQuery,
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            placeholder = { Text("Search name, value, package…") },
            singleLine = true,
            trailingIcon = { if (query.isNotEmpty()) TextButton(onClick = { onQuery("") }) { Text("Clear") } },
        )
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            StockFilter.entries.forEach {
                FilterChip(selected = filter == it, onClick = { onFilter(it) }, label = { Text(it.label) })
            }
        }
        LazyColumn(Modifier.fillMaxSize()) {
            if (parts.isEmpty()) item { Note("No matching parts.") }
            items(parts, key = { it.id }) { p ->
                val available = catalog.available(p)
                PartRow(
                    name = p.name,
                    detail = catalog.locationPath(p).ifEmpty { "No location" },
                    trailing = p.qty(available),
                    warn = available < 0 || catalog.isLow(p),
                ) { onPart(p.id) }
            }
        }
    }
}

@Composable
private fun Field(label: String, value: String) {
    if (value.isEmpty()) return
    Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun PartDetail(catalog: Catalog, part: Part) {
    val uri = LocalUriHandler.current
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Text(
                catalog.locationPath(part).ifEmpty { "No location" },
                Modifier.padding(16.dp),
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
            )
            Field("Available", part.qty(catalog.available(part)))
            Field("Owned", part.qty(part.owned))
            Field("Reserved", catalog.reserved(part).takeIf { it > 0 }?.let(part::qty).orEmpty())
            Field("On order", catalog.onOrder(part).takeIf { it > 0 }?.let(part::qty).orEmpty())
            Field("Minimum stock", part.minQuantity.takeIf { it > 0 }?.let(part::qty).orEmpty())
            Heading("Details")
            Field("Part number", part.mpn)
            Field("Value", part.value)
            Field("Package", part.pkg)
            Field("Type", catalog.typePath(part))
            Field("Manufacturer", catalog.manufacturer(part))
            Field("Description", part.description)
            Field("Notes", part.notes)
            val link = part.datasheetUrl.trim()
            // Only web links: the catalog is world-writable, so don't launch other schemes.
            if (link.startsWith("https://", true) || link.startsWith("http://", true)) {
                TextButton(onClick = { runCatching { uri.openUri(link) } }, Modifier.padding(horizontal = 4.dp)) {
                    Text("Open datasheet")
                }
            }
        }
        val usages = catalog.usagesOfPart(part.id)
        if (usages.isNotEmpty()) item {
            Heading("Used in")
            usages.forEach { u ->
                val built = if (u.consumed > 0) ", ${part.qty(u.consumed)} built" else ""
                Field(catalog.projectById[u.projectId]?.name ?: "Unknown project", part.qty(u.quantity) + built)
            }
        }
    }
}

@Composable
private fun ProjectList(catalog: Catalog, onProject: (Long) -> Unit) {
    LazyColumn(Modifier.fillMaxSize()) {
        if (catalog.projects.isEmpty()) item { Note("No projects.") }
        items(catalog.projects, key = { it.id }) { p ->
            val count = catalog.usagesOfProject(p.id).size
            PartRow(p.name, catalog.status(p).ifEmpty { "No status" }, "$count", warn = false) { onProject(p.id) }
        }
    }
}

/** A project's pick list, grouped by storage location. */
@Composable
private fun ProjectDetail(catalog: Catalog, project: Project, onPart: (Long) -> Unit) {
    val groups = catalog.usagesOfProject(project.id)
        .mapNotNull { u -> catalog.partById[u.partId]?.let { it to u } }
        .groupBy { (part, _) -> catalog.locationPath(part).ifEmpty { "No location" } }
        .toList()
        .sortedWith { a, b -> naturalCompare(a.first, b.first) }
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            if (project.description.isNotEmpty()) Note(project.description)
            if (groups.isEmpty()) Note("No parts assigned.")
        }
        groups.forEach { (location, rows) ->
            item { Heading(location) }
            items(rows, key = { (part, _) -> part.id }) { (part, usage) ->
                val detail = if (usage.reserved == 0L) "Built" else usage.notes.ifEmpty { "To pick" }
                PartRow(part.name, detail, part.qty(usage.quantity), warn = catalog.available(part) < 0) { onPart(part.id) }
            }
        }
    }
}
