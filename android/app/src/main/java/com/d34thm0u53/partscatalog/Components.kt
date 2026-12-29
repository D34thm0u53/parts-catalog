package com.d34thm0u53.partscatalog

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import java.math.BigDecimal
import java.math.RoundingMode

/** "0.12", "0.0034" (sub-cent prices keep their digits), plus the currency if known. */
fun money(amount: Double, currency: String = ""): String {
    var d = BigDecimal.valueOf(amount).setScale(4, RoundingMode.HALF_UP).stripTrailingZeros()
    if (d.scale() < 2) d = d.setScale(2)
    return if (currency.isEmpty()) d.toPlainString() else "${d.toPlainString()} $currency"
}

fun isWebLink(url: String) = url.trim().let { it.startsWith("https://", true) || it.startsWith("http://", true) }

@Composable
fun Note(text: String) = Text(text, Modifier.padding(16.dp))

@Composable
fun Heading(text: String) = Text(
    text,
    Modifier.padding(start = 16.dp, top = 20.dp, end = 16.dp, bottom = 4.dp),
    style = MaterialTheme.typography.titleSmall,
    color = MaterialTheme.colorScheme.primary,
)

@Composable
fun Field(label: String, value: String) {
    if (value.isEmpty()) return
    Column(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) {
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.bodyLarge)
    }
}

/** Only web links open: the catalog is world-writable, so other schemes are never launched. */
@Composable
fun LinkButton(label: String, url: String) {
    val uri = LocalUriHandler.current
    if (isWebLink(url)) {
        TextButton(onClick = { runCatching { uri.openUri(url.trim()) } }, Modifier.padding(horizontal = 4.dp)) { Text(label) }
    }
}

/** A list entry: title and detail on the left, [trailing] on the right. */
@Composable
fun ItemRow(title: String, detail: String, trailing: String = "", warn: Boolean = false, onClick: (() -> Unit)? = null) {
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = if (detail.isEmpty()) null else ({ Text(detail) }),
        trailingContent = {
            Text(
                trailing,
                style = MaterialTheme.typography.titleMedium,
                color = if (warn) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
            )
        },
        modifier = if (onClick == null) Modifier else Modifier.clickable(onClick = onClick),
    )
    HorizontalDivider()
}

/** A row of buttons that wraps on narrow screens. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Actions(content: @Composable () -> Unit) {
    FlowRow(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) { content() }
}

@Composable
fun SearchBox(query: String, placeholder: String, action: (@Composable () -> Unit)? = null, onQuery: (String) -> Unit) {
    OutlinedTextField(
        query,
        onQuery,
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        placeholder = { Text(placeholder) },
        singleLine = true,
        trailingIcon = {
            Row(Modifier.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (query.isNotEmpty()) TextButton(onClick = { onQuery("") }) { Text("Clear") }
                action?.invoke()
            }
        },
    )
}

@Composable
fun TextInput(
    label: String,
    value: String,
    onValue: (String) -> Unit,
    keyboard: KeyboardType = KeyboardType.Text,
    lines: Int = 1,
    capitalize: Boolean = false,
) {
    OutlinedTextField(
        value,
        onValue,
        Modifier.fillMaxWidth().padding(vertical = 2.dp),
        label = { Text(label) },
        singleLine = lines == 1,
        minLines = lines,
        keyboardOptions = KeyboardOptions(
            keyboardType = keyboard,
            capitalization = if (capitalize) KeyboardCapitalization.Sentences else KeyboardCapitalization.None,
        ),
    )
}

@Composable
fun CheckRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.clickable { onChange(!checked) }, verticalAlignment = Alignment.CenterVertically) {
        Checkbox(checked, onChange)
        Text(label, Modifier.padding(end = 8.dp))
    }
}

data class Option(val id: Long, val label: String, val depth: Int = 0)

fun treeOptions(tree: Tree, none: String? = null, exclude: Long = 0) =
    listOfNotNull(none?.let { Option(0, it) }) + tree.flatten(exclude).map { (n, depth) -> Option(n.id, n.name, depth) }

fun lookupOptions(rows: List<Lookup>, none: String? = null) =
    listOfNotNull(none?.let { Option(0, it) }) + rows.map { Option(it.id, it.name) }

fun partOptions(catalog: Catalog, parts: List<Part> = catalog.parts) = parts.map {
    Option(it.id, "${it.name}${if (it.value.isEmpty()) "" else " · ${it.value}"} (${catalog.available(it)} avail.)")
}

/** A read-only field that opens a searchable list; works for a handful of options or hundreds. */
@Composable
fun SelectField(
    label: String,
    options: List<Option>,
    selected: Long,
    modifier: Modifier = Modifier.fillMaxWidth(),
    search: ((String) -> List<Option>)? = null,
    onSelect: (Long) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box(modifier.padding(vertical = 2.dp)) {
        OutlinedTextField(
            options.firstOrNull { it.id == selected }?.label.orEmpty(),
            {},
            Modifier.fillMaxWidth(),
            readOnly = true,
            label = { Text(label) },
            singleLine = true,
        )
        Box(Modifier.matchParentSize().clickable { open = true })
    }
    if (!open) return
    var query by remember { mutableStateOf("") }
    val shown = when {
        query.isBlank() -> options
        search != null -> search(query)
        else -> options.filter { it.label.contains(query.trim(), ignoreCase = true) }
    }
    AlertDialog(
        onDismissRequest = { open = false },
        title = { Text(label) },
        text = {
            Column {
                if (options.size > 8) TextInput("Search", query, { query = it })
                LazyColumn(Modifier.height(360.dp)) {
                    items(shown, key = { it.id }) { o ->
                        Text(
                            o.label,
                            Modifier.fillMaxWidth()
                                .clickable { onSelect(o.id); open = false }
                                .padding(start = (o.depth * 16).dp, top = 12.dp, bottom = 12.dp),
                            color = if (o.id == selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { open = false }) { Text("Cancel") } },
    )
}

/** A button that asks before doing something that can't be undone. */
@Composable
fun ConfirmButton(label: String, question: String, enabled: Boolean = true, onConfirm: () -> Unit) {
    var asking by remember { mutableStateOf(false) }
    TextButton(onClick = { asking = true }, enabled = enabled) { Text(label) }
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            text = { Text(question) },
            confirmButton = { TextButton(onClick = { asking = false; onConfirm() }) { Text(label) } },
            dismissButton = { TextButton(onClick = { asking = false }) { Text("Cancel") } },
        )
    }
}

/**
 * A form in a dialog. It stays open until the caller closes it, so a rejected save keeps what was
 * typed and shows the server's reason.
 */
@Composable
fun FormDialog(
    model: CatalogViewModel,
    title: String,
    onDismiss: () -> Unit,
    onSave: () -> Unit,
    saveLabel: String = "Save",
    valid: Boolean = true,
    content: @Composable () -> Unit,
) {
    DisposableEffect(Unit) {
        model.writeError = null
        model.openForms++
        onDispose { model.openForms-- }
    }
    AlertDialog(
        onDismissRequest = {},
        title = { Text(title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                model.writeError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                content()
            }
        },
        confirmButton = { TextButton(onClick = onSave, enabled = valid && !model.busy) { Text(saveLabel) } },
        dismissButton = { TextButton(onClick = { model.writeError = null; onDismiss() }) { Text("Cancel") } },
    )
}
