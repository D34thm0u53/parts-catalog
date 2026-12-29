package com.d34thm0u53.partscatalog

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

private fun validCount(text: String, atLeast: Long = 1) = text.toLongOrNull()?.takeIf { it in atLeast..UInt.MAX_VALUE.toLong() }

@Composable
fun ProjectsScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav) {
    var query by rememberSaveable { mutableStateOf("") }
    var status by rememberSaveable { mutableStateOf(0L) }
    var adding by remember { mutableStateOf(false) }
    val rows = catalog.projects.filter {
        (status == 0L || it.statusId == status) && it.name.contains(query.trim(), ignoreCase = true)
    }
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            SearchBox(query, "Search projects…") { query = it }
            Column(Modifier.padding(horizontal = 16.dp)) {
                SelectField("Status", lookupOptions(catalog.statuses, "All statuses"), status) { status = it }
            }
            TextButton(onClick = { adding = true }, Modifier.padding(horizontal = 8.dp)) { Text("+ New project") }
            if (rows.isEmpty()) Note("No projects.")
        }
        items(rows, key = { it.id }) { p ->
            val usages = catalog.usagesOfProject(p.id)
            val short = usages.count { u -> catalog.partById[u.partId]?.let { catalog.available(it) < 0 } == true }
            val detail = listOf(
                catalog.status(p).ifEmpty { "No status" },
                "${usages.sumOf { it.quantity }} units",
                if (short > 0) "$short over-allocated" else "",
            ).filter { it.isNotEmpty() }.joinToString(" · ")
            ItemRow(p.name, detail, "${usages.size}", warn = short > 0) { nav.open("project/${p.id}") }
        }
    }
    if (adding) {
        ProjectForm(model, catalog, null, status, { adding = false }) { id ->
            adding = false
            if (id != null) nav.open("project/$id")
        }
    }
}

@Composable
private fun ProjectForm(
    model: CatalogViewModel,
    catalog: Catalog,
    project: Project?,
    initialStatus: Long,
    onDismiss: () -> Unit,
    onSaved: (Long?) -> Unit,
) {
    val original = remember { project?.let { catalog.row("project", it.id) } }
    var name by remember { mutableStateOf(project?.name.orEmpty()) }
    var status by remember {
        mutableStateOf(project?.statusId ?: initialStatus.takeIf { it != 0L } ?: catalog.statuses.firstOrNull()?.id ?: 0L)
    }
    var url by remember { mutableStateOf(project?.url.orEmpty()) }
    var description by remember { mutableStateOf(project?.description.orEmpty()) }

    fun save() {
        val known = catalog.projectById.keys
        model.write(
            if (project == null) "Created \"${name.trim()}\"" else "Saved",
            done = { after -> onSaved(if (project != null) null else after.projects.filter { it.id !in known }.maxOfOrNull { it.id }) },
        ) { api ->
            if (project == null) {
                api.call("create_project", name, status, description, url)
            } else {
                api.requireUnchanged("project", project.id, original!!)
                api.call("update_project", project.id, name, status, description, url)
            }
        }
    }

    FormDialog(model, if (project == null) "New project" else "Edit project", onDismiss, ::save, valid = name.isNotBlank()) {
        TextInput("Name", name, { name = it }, capitalize = true)
        SelectField("Status", lookupOptions(catalog.statuses, "(none)"), status) { status = it }
        TextInput("Link (repo, notes…)", url, { url = it }, KeyboardType.Uri)
        TextInput("Description", description, { description = it }, lines = 3, capitalize = true)
    }
}

/** A project's pick list, grouped by storage location, with everything that changes it. */
@Composable
fun ProjectScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav, id: Long) {
    val project = catalog.projectById[id] ?: return Note("This project no longer exists.")
    var editing by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    var bom by rememberSaveable { mutableStateOf(false) }

    val usages = catalog.usagesOfProject(id)
    val groups = usages
        .mapNotNull { u -> catalog.partById[u.partId]?.let { it to u } }
        .sortedWith { a, b -> naturalCompare(a.first.name, b.first.name) }
        .groupBy { (part, _) -> catalog.locationPath(part).ifEmpty { "No location" } }
        .toList()
        .sortedWith { a, b -> naturalCompare(a.first, b.first) }
    val toBuild = usages.sumOf { it.reserved }
    // Estimate from the last price paid; parts never bought with a price are left out.
    val priced = usages.mapNotNull { u -> catalog.lastPrice(u.partId)?.let { it to u.quantity } }
    val cost = if (priced.isEmpty()) "" else {
        val currency = priced.map { it.first.currency }.distinct().singleOrNull().orEmpty()
        val some = if (priced.size < usages.size) " (${priced.size}/${usages.size} priced)" else ""
        "about ${money(priced.sumOf { (price, qty) -> price.price * qty }, currency)}$some"
    }

    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Field("Status", catalog.status(project).ifEmpty { "No status" })
            Field("Description", project.description)
            if (isWebLink(project.url)) LinkButton("Open link", project.url) else Field("Link", project.url)
            Field("Parts cost", cost)
            Actions {
                TextButton(onClick = { editing = true }) { Text("Edit") }
                TextButton(onClick = { adding = true }, enabled = catalog.parts.isNotEmpty()) { Text("+ Add part") }
                TextButton(onClick = { bom = !bom }) { Text(if (bom) "Close BOM" else "Check / import BOM") }
                if (toBuild > 0) {
                    ConfirmButton(
                        "Mark built",
                        "Mark this project as built? $toBuild reserved unit(s) will be taken out of stock. You can undo this per part.",
                        !model.busy,
                    ) { model.write("Used up $toBuild unit(s)") { it.call("build_project", id) } }
                } else if (usages.any { it.consumed > 0 }) {
                    Text("All parts built in", Modifier.padding(12.dp))
                }
                ConfirmButton("Delete", "Delete project \"${project.name}\"? Its parts are kept. This cannot be undone.", !model.busy) {
                    model.write("Deleted ${project.name}", done = { nav.back() }) { it.call("delete_project", id) }
                }
            }
            if (bom) BomSection(model, catalog, nav, id)
            if (usages.isEmpty()) Note("No parts assigned yet.")
        }
        groups.forEach { (location, rows) ->
            item(key = "location:$location") { Heading(location) }
            items(rows, key = { (_, u) -> u.id }) { (part, u) ->
                val short = catalog.available(part) < 0 && u.reserved > 0
                val coming = catalog.onOrder(part)
                val detail = listOf(
                    "${part.owned} owned, ${catalog.available(part)} avail.",
                    if (short && coming > 0) "$coming on order" else "",
                ).filter { it.isNotEmpty() }.joinToString(" · ")
                UsageRow(model, part, u, part.name, detail, warn = short) { nav.open("part/${part.id}") }
            }
        }
    }

    if (editing) ProjectForm(model, catalog, project, 0, { editing = false }) { editing = false }
    if (adding) AddPartToProject(model, catalog, id) { adding = false }
}

/** One part↔project assignment, with its build and edit actions. Shared by both detail screens. */
@Composable
fun UsageRow(
    model: CatalogViewModel,
    part: Part,
    usage: Usage,
    title: String,
    detail: String,
    warn: Boolean = false,
    onOpen: () -> Unit,
) {
    var editing by remember { mutableStateOf(false) }
    val built = if (usage.consumed > 0) "Built ${usage.consumed}/${usage.quantity}" else ""
    ItemRow(
        title,
        listOf(detail, built, usage.notes).filter { it.isNotEmpty() }.joinToString("\n"),
        part.qty(usage.quantity),
        warn,
        onOpen,
    )
    Actions {
        val left = usage.reserved
        if (left > 0) {
            TextButton(onClick = { model.write("Used up $left") { it.call("consume_part_usage", usage.id, left) } }, enabled = !model.busy) {
                Text("Built ✓")
            }
        }
        if (usage.consumed > 0) {
            TextButton(
                onClick = { model.write("Put back ${usage.consumed}") { it.call("unconsume_part_usage", usage.id, usage.consumed) } },
                enabled = !model.busy,
            ) { Text("Undo build") }
        }
        TextButton(onClick = { editing = true }) { Text("Edit qty") }
        ConfirmButton("Remove", "Remove ${part.name} from this project?", !model.busy) {
            model.write("Removed") { it.call("remove_part_usage", usage.id) }
        }
    }
    if (editing) {
        var quantity by remember { mutableStateOf(usage.quantity.toString()) }
        var notes by remember { mutableStateOf(usage.notes) }
        val count = validCount(quantity, maxOf(1, usage.consumed))
        FormDialog(
            model, part.name, { editing = false },
            onSave = { model.write("Saved", { editing = false }) { it.call("update_part_usage", usage.id, count!!, notes) } },
            valid = count != null,
        ) {
            TextInput("Quantity", quantity, { quantity = it }, KeyboardType.Number)
            TextInput("Notes", notes, { notes = it })
        }
    }
}

@Composable
private fun AddPartToProject(model: CatalogViewModel, catalog: Catalog, projectId: Long, onClose: () -> Unit) {
    var partId by remember { mutableStateOf(0L) }
    var quantity by remember { mutableStateOf("1") }
    var notes by remember { mutableStateOf("") }
    val count = validCount(quantity)
    FormDialog(
        model, "Add part", onClose,
        onSave = { model.write("Added", { onClose() }) { it.call("add_part_usage", partId, projectId, count!!, notes) } },
        saveLabel = "Add",
        valid = partId != 0L && count != null,
    ) {
        SelectField(
            "Part", partOptions(catalog), partId,
            search = { partOptions(catalog, catalog.search(it)) },
        ) { partId = it }
        TextInput("Quantity", quantity, { quantity = it }, KeyboardType.Number)
        TextInput("Notes", notes, { notes = it })
    }
}

/** From a part's page: assign it to a project. */
@Composable
fun AssignForm(model: CatalogViewModel, catalog: Catalog, part: Part, onClose: () -> Unit) {
    var projectId by remember { mutableStateOf(0L) }
    var quantity by remember { mutableStateOf("1") }
    var notes by remember { mutableStateOf("") }
    val count = validCount(quantity)
    FormDialog(
        model, "Add to project", onClose,
        onSave = { model.write("Added", { onClose() }) { it.call("add_part_usage", part.id, projectId, count!!, notes) } },
        saveLabel = "Add",
        valid = projectId != 0L && count != null,
    ) {
        SelectField("Project", catalog.projects.map { Option(it.id, it.name) }, projectId) { projectId = it }
        TextInput("Quantity", quantity, { quantity = it }, KeyboardType.Number)
        TextInput("Notes", notes, { notes = it })
    }
}
