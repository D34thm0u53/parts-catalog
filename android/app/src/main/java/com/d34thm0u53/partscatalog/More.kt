package com.d34thm0u53.partscatalog

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.ui.platform.LocalContext
import java.time.LocalDate
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ClipboardManager
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.material3.OutlinedTextField
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.ui.unit.dp
import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject

/** Pages reached from the More tab. */
val PAGES = linkedMapOf(
    "types" to "Part types",
    "locations" to "Storage locations",
    "manufacturers" to "Manufacturers",
    "statuses" to "Project statuses",
    "suppliers" to "Suppliers",
    "settings" to "Settings",
)

@Composable
fun MoreScreen(model: CatalogViewModel, catalog: Catalog, nav: Nav) {
    val context = LocalContext.current
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { uri: Uri? ->
        if (uri != null) {
            val ok = runCatching {
                context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(catalog.csv().toByteArray()) }
            }.isSuccess
            model.message = if (ok) "Exported ${catalog.parts.size} parts" else "Export failed"
        }
    }
    LazyColumn(Modifier.fillMaxSize()) {
        items(PAGES.entries.toList(), key = { it.key }) { (key, label) -> ItemRow(label, "") { nav.open(key) } }
        item {
            ItemRow("Export CSV", "Save every part to a file") { export.launch("parts-${LocalDate.now()}.csv") }
        }
    }
}

/** Editor for a tree table: part types or storage locations. */
@Composable
fun TreeScreen(model: CatalogViewModel, tree: Tree, noun: String, table: String, partsIn: (Long) -> Int) {
    // The node being edited (null = none open); id 0 adds a new node under its parent.
    var editing by remember { mutableStateOf<Node?>(null) }
    fun add(parent: Long) {
        editing = Node(0, "", parent, "", tree.children(parent).size.toLong())
    }
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            TextButton(onClick = { add(0) }, Modifier.padding(horizontal = 8.dp)) { Text("+ New $noun") }
            if (tree.byId.isEmpty()) Note("No ${noun}s yet.")
        }
        items(tree.flatten(), key = { it.first.id }) { (node, depth) ->
            Column(Modifier.padding(start = (depth * 20).dp)) {
                val total = tree.descendants(node.id).sumOf(partsIn)
                ItemRow(node.name, node.description, "$total")
                Actions {
                    TextButton(onClick = { add(node.id) }) { Text("+ sub") }
                    TextButton(onClick = { editing = node }) { Text("Edit") }
                    ConfirmButton("Delete", "Delete $noun \"${node.name}\"? This cannot be undone.", !model.busy) {
                        model.write("Deleted ${node.name}") { it.call("delete_$table", node.id) }
                    }
                }
            }
        }
    }
    editing?.let { node ->
        var name by remember { mutableStateOf(node.name) }
        var parent by remember { mutableStateOf(node.parentId) }
        var description by remember { mutableStateOf(node.description) }
        var order by remember { mutableStateOf(node.sortOrder.toString()) }
        FormDialog(
            model, if (node.id == 0L) "New $noun" else "Edit $noun", { editing = null },
            onSave = {
                model.write("Saved", { editing = null }) {
                    if (node.id == 0L) it.call("create_$table", name, parent, description, order.toInt())
                    else it.call("update_$table", node.id, name, parent, description, order.toInt())
                }
            },
            valid = name.isNotBlank() && order.toIntOrNull() != null,
        ) {
            TextInput("Name", name, { name = it }, capitalize = true)
            SelectField("Parent", treeOptions(tree, "(top level)", exclude = node.id.takeIf { it != 0L } ?: -1), parent) { parent = it }
            TextInput("Description", description, { description = it }, capitalize = true)
            TextInput("Order", order, { order = it }, KeyboardType.Number)
        }
    }
}

/** Editor for a flat table. [ordered] rows have a sort order (statuses); others have a website. */
@Composable
fun LookupScreen(model: CatalogViewModel, rows: List<Lookup>, noun: String, table: String, ordered: Boolean, usedBy: (Long) -> Int) {
    var editing by remember { mutableStateOf<Lookup?>(null) }
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            TextButton(onClick = { editing = Lookup(0, "", "", rows.size.toLong()) }, Modifier.padding(horizontal = 8.dp)) {
                Text("+ New $noun")
            }
            if (rows.isEmpty()) Note("Nothing here yet.")
        }
        items(rows, key = { it.id }) { row ->
            ItemRow(row.name, if (ordered) "Order ${row.sortOrder}" else row.website, "${usedBy(row.id)}")
            Actions {
                TextButton(onClick = { editing = row }) { Text("Edit") }
                ConfirmButton("Delete", "Delete $noun \"${row.name}\"? This cannot be undone.", !model.busy) {
                    model.write("Deleted ${row.name}") { it.call("delete_$table", row.id) }
                }
                LinkButton("Website", row.website)
            }
        }
    }
    editing?.let { row ->
        var name by remember { mutableStateOf(row.name) }
        var extra by remember { mutableStateOf(if (ordered) row.sortOrder.toString() else row.website) }
        FormDialog(
            model, if (row.id == 0L) "New $noun" else "Edit $noun", { editing = null },
            onSave = {
                val second: Any = if (ordered) extra.toInt() else extra
                model.write("Saved", { editing = null }) {
                    if (row.id == 0L) it.call("create_$table", name, second) else it.call("update_$table", row.id, name, second)
                }
            },
            valid = name.isNotBlank() && (!ordered || extra.toIntOrNull() != null),
        ) {
            TextInput("Name", name, { name = it }, capitalize = true)
            if (ordered) TextInput("Order", extra, { extra = it }, KeyboardType.Number)
            else TextInput("Website", extra, { extra = it }, KeyboardType.Uri)
        }
    }
}

/** The identity inside a SpacetimeDB token (a JWT), for display. */
private fun identityOf(token: String) = runCatching {
    JSONObject(String(Base64.getUrlDecoder().decode(token.split('.')[1]))).getString("hex_identity")
}.getOrNull()

@Composable
fun SettingsScreen(model: CatalogViewModel) {
    val saved = model.settings
    var host by remember(saved) { mutableStateOf(saved.host) }
    var database by remember(saved) { mutableStateOf(saved.database) }
    var token by remember(saved) { mutableStateOf(saved.token) }
    var showToken by remember { mutableStateOf(false) }
    val clipboard: ClipboardManager = LocalClipboardManager.current

    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Column(Modifier.padding(16.dp)) {
                TextInput("Server", host, { host = it }, KeyboardType.Uri)
                TextInput("Database", database, { database = it })
                OutlinedTextField(
                    token,
                    { token = it },
                    Modifier.fillMaxWidth(),
                    label = { Text("Token (blank = new identity)") },
                    singleLine = true,
                    visualTransformation = if (showToken) VisualTransformation.None else PasswordVisualTransformation(),
                )
                Actions {
                    TextButton(onClick = { showToken = !showToken }) { Text(if (showToken) "Hide token" else "Show token") }
                    TextButton(
                        onClick = { model.connect(host, database, token); model.message = "Settings saved" },
                        enabled = host.isNotBlank() && database.isNotBlank() && !model.busy,
                    ) { Text("Save & reconnect") }
                    TextButton(onClick = { host = BuildConfig.STDB_HOST; database = BuildConfig.STDB_DB }) { Text("Defaults") }
                }
            }
            AccessSection(model, identityOf(saved.token)) { clipboard.setText(AnnotatedString(it)) }
        }
    }
}

@Composable
private fun AccessSection(model: CatalogViewModel, identity: String?, copy: (String) -> Unit) {
    val access = model.access
    LaunchedEffect(model.settings.host, model.settings.database) { if (model.settings.token.isNotEmpty()) model.loadAccess() }
    Heading("Access")
    if (identity != null) {
        Field("This device", identity)
        TextButton(onClick = { copy(identity) }) { Text("Copy identity") }
    }
    if (access == null) {
        TextButton(onClick = model::loadAccess) { Text("Check access (creates an identity if needed)") }
        return
    }
    Field("Role", access.role)
    Note("Anyone can read and change the catalog. The editor list is kept for later but isn't enforced.")

    fun change(reducer: String, message: String, vararg args: Any) =
        model.write(message, { model.loadAccess() }) { it.call(reducer, *args) }

    var name by remember { mutableStateOf("") }
    var other by remember { mutableStateOf("") }
    var admin by remember { mutableStateOf(false) }
    Column(Modifier.padding(horizontal = 16.dp)) {
        if (access.unclaimed) {
            Text("This catalog has no editors yet. The first to claim it becomes its admin.")
            TextInput("Name for this device", name, { name = it })
            TextButton(onClick = { change("claim_admin", "You are now the admin", name) }) { Text("Claim admin") }
            return@Column
        }
        if (access.role != "admin") return@Column
        access.editors.forEach { e ->
            ItemRow(e.name.ifEmpty { "(unnamed)" }, e.identity.take(16) + "…", if (e.admin) "admin" else "editor")
            val arg = JSONArray().put("0x${e.identity}")
            Actions {
                TextButton(onClick = { change("set_editor", "Saved", arg, e.name, !e.admin) }) {
                    Text(if (e.admin) "Make editor" else "Make admin")
                }
                ConfirmButton("Remove", "Remove write access for ${e.name.ifEmpty { "this identity" }}?") {
                    change("remove_editor", "Editor removed", arg)
                }
            }
        }
        Text("Add an editor")
        TextInput("Identity (64 hex digits)", other, { other = it })
        TextInput("Name", name, { name = it })
        CheckRow("Admin (can manage editors)", admin) { admin = it }
        val hex = other.trim().removePrefix("0x")
        TextButton(
            onClick = { change("set_editor", "Editor saved", JSONArray().put("0x$hex"), name.trim(), admin) },
            enabled = hex.matches(Regex("[0-9a-fA-F]{64}")),
        ) { Text("Add editor") }
    }
}
