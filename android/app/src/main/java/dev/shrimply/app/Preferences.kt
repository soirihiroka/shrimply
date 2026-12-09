package dev.shrimply.app

import android.app.Activity
import android.content.Intent
import android.graphics.Typeface
import android.os.Bundle
import android.provider.DocumentsContract
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.focusable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.window.embedding.SplitAttributes
import androidx.window.embedding.SplitController
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import java.io.File

internal class SettingsSession(private val timeline: TimelineSession, scope: CoroutineScope) {
    private val document = MutableStateFlow<JSONObject?>(null)
    val snapshot = document.asStateFlow()
    private val requests = Mutex()
    private var encoded = ""
    var failure by mutableStateOf<String?>(null)
        private set

    init {
        scope.launch {
            document.subscriptionCount.map { it > 0 }.distinctUntilChanged().collectLatest { visible ->
                if (visible) while (isActive) {
                    try {
                        request()
                        failure = null
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (error: Exception) {
                        failure = error.message
                    }
                    delay(1_000)
                }
            }
        }
    }

    suspend fun request(command: JSONObject? = null): JSONObject = requests.withLock {
        val result = if (command == null) timeline.request("preferences_schema")
            else timeline.request(JSONObject(command.toString()).put("op", "preferences"))
        val json = withContext(Dispatchers.Default) { result.toString() }
        if (encoded != json) {
            encoded = json
            document.value = result
        }
        result
    }
}

class AboutActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val about = JSONObject(NativeTimeline.about())
        setContent {
            val uriHandler = LocalUriHandler.current
            SettingsTheme {
                PreferencesPage(tr("About Shrimply"), backLabel = tr("Back"), back = ::finish) {
                    Column(Modifier.fillMaxWidth().padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        AppLogo(72.dp)
                        Text(about.getString("name"), style = MaterialTheme.typography.headlineSmall)
                        Text(about.getString("description"), textAlign = TextAlign.Center)
                    }
                    SettingsGroup {
                        SettingsRow(tr("Version"), about.getString("version"))
                    }
                    SettingsGroup(tr("Credits")) {
                        about.getJSONArray("credits").objects().forEach { credit ->
                            SettingsRow(credit.getString("heading"), credit.getString("entries"))
                        }
                    }
                    SettingsGroup {
                        about.getJSONArray("links").objects().forEach { link ->
                            SettingsRow(link.getString("label"),
                                modifier = Modifier.clickable(role = Role.Button) { uriHandler.openUri(link.getString("url")) },
                                trailing = { Icon(iconVector("go-next-symbolic"), null, Modifier.size(16.dp)) })
                        }
                    }
                }
            }
        }
    }
}

class SettingsDetailActivity : SettingsActivity()

open class SettingsActivity : ComponentActivity() {
    private var editor: EditorModel? = null
    private val home get() = this !is SettingsDetailActivity

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val model = EditorModel.forTask(taskId) ?: run { finish(); return }
        editor = model
        enableEdgeToEdge()
        val splits = SplitController.getInstance(this).splitInfoList(this)
        val category = intent.getStringExtra("category")
        val fontPicker = intent.getLongExtra("font_picker", 0)
        setContent {
            val splitInfo by splits.collectAsState(initial = emptyList())
            val split = splitInfo.any { it.splitAttributes.splitType != SplitAttributes.SplitType.SPLIT_TYPE_EXPAND }
            SettingsTheme {
                MenuInputScope(remember { mutableStateOf("touch") }) {
                    PreferencesScreen(model, split, category, fontPicker)
                }
            }
        }
    }

    private fun openPage(category: String, fontPicker: Long = 0, target: JSONObject? = null) {
        editor?.settingsCategory = category
        startActivity(Intent(this, SettingsDetailActivity::class.java)
            .putExtra("category", category).putExtra("font_picker", fontPicker)
            .putExtra("search_target", target?.toString()))
    }

    override fun onDestroy() {
        val fontPicker = intent.getLongExtra("font_picker", 0)
        if (isFinishing && (home || fontPicker != 0L)) editor?.let { model ->
            model.viewModelScope.launch {
                try {
                    if (home) model.settings.request(JSONObject().put("action", "preferences_close"))
                    else model.settings.request(JSONObject().put("action", "font_close").put("picker", fontPicker))
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    android.util.Log.w("Shrimply", "Could not close Settings", error)
                }
            }
        }
        super.onDestroy()
    }

    @Composable
    private fun PreferencesScreen(model: EditorModel, split: Boolean, categoryId: String?, fontPicker: Long) {
        val fontPage = fontPicker != 0L
        val lifecycleState by lifecycle.currentStateFlow.collectAsState()
        val handlesPrompts = !home && lifecycleState == Lifecycle.State.RESUMED
        val timeline = model.timeline
        val files = model.projects
        val context = LocalContext.current
        val scope = rememberCoroutineScope()
        val projectServerAccess = rememberProjectServerAccess()
        val document by model.settings.snapshot.collectAsStateWithLifecycle()
        var failure by remember { mutableStateOf<String?>(null) }
        var busy by remember { mutableStateOf(false) }
        var pendingSource by rememberSaveable { mutableStateOf<String?>(null) }
        var deliveredSource by rememberSaveable { mutableStateOf<String?>(null) }
        suspend fun request(command: JSONObject): JSONObject? {
            val interactive = command.optString("action") !in listOf("font_visible", "font_search", "category_search")
            if (interactive) busy = true
            return try {
                if (command.optString("action") == "project_server_check") projectServerAccess()
                val result = model.settings.request(command)
                if (result.has("show_in_files")) files.showInFiles(result.getString("show_in_files"))
                if (interactive) failure = null
                result
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failure = error.message
                null
            } finally {
                if (interactive) busy = false
            }
        }
        val send: (JSONObject) -> Unit = { command ->
            scope.launch {
                val result = request(command)
                if (result != null && command.optString("action") == "font_open") {
                    val picker = result.optJSONObject("font_picker")?.getJSONObject("close")?.getLong("picker")
                    val page = categoryId ?: model.settingsCategory
                    if (page != null && picker != null) openPage(page, picker)
                }
            }
        }
        val sourcePicker = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val source = pendingSource?.let(::JSONObject)
            pendingSource = null
            if (source != null) scope.launch {
                val uri = result.data?.data?.takeIf { result.resultCode == Activity.RESULT_OK }
                if (uri == null) request(source.getJSONObject("cancel"))
                else try {
                    request(JSONObject(source.getJSONObject("complete").toString())
                        .put("path", files.sourcePath(uri) ?: JSONObject.NULL))
                } catch (error: Exception) { failure = error.message }
            }
        }
        val source = document?.optJSONObject("source_picker").takeIf { handlesPrompts }
        LaunchedEffect(source?.getString("id")) {
            val picker = source ?: return@LaunchedEffect
            if (deliveredSource == picker.getString("id")) return@LaunchedEffect
            deliveredSource = picker.getString("id")
            pendingSource = picker.toString()
            val folder = picker.getBoolean("folder")
            val intent = Intent(if (folder) Intent.ACTION_OPEN_DOCUMENT_TREE else Intent.ACTION_OPEN_DOCUMENT)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                .putExtra(Intent.EXTRA_TITLE, picker.getString("title"))
                .putExtra(DocumentsContract.EXTRA_INITIAL_URI, ProjectDocumentsProvider.directoryUri(context, File(context.filesDir, "projects")))
            if (!folder) intent.addCategory(Intent.CATEGORY_OPENABLE).type = "*/*"
            sourcePicker.launch(intent)
        }
        val current = document
        val pages = current?.getJSONArray("controls")?.objects().orEmpty()
        val category = if (home) null else pages.firstOrNull { it.getString("id") == categoryId }
            ?: pages.firstOrNull()
        val searchModel = current?.optJSONObject("search").takeIf { home }
        var query by rememberSaveable { mutableStateOf<String?>(null) }
        LaunchedEffect(query, searchModel != null) {
            if (searchModel != null) request(searchModel.searchCommand(query))
        }
        BackHandler(query != null) { query = null }
        val target = remember { intent.getStringExtra("search_target")?.let(::JSONObject) }
        val sections = category?.getJSONArray("controls")?.objects().orEmpty()
        val font = current?.optJSONObject("font_picker")?.takeIf {
            fontPage && it.getJSONObject("close").getLong("picker") == fontPicker
        }
        LaunchedEffect(current != null, font != null) {
            if (fontPage && current != null && font == null) finish()
        }
        val title = font?.getString("title") ?: category?.getString("label")
            ?: current?.getString("title") ?: tr("Settings")
        val background = if (home && split) MaterialTheme.colorScheme.surface else MaterialTheme.colorScheme.surfaceContainer
        val enabled = !busy
        if (category != null && handlesPrompts) SideEffect { model.settingsCategory = category.getString("id") }
        val controls: @Composable (List<JSONObject>, JSONObject?) -> Unit = { entries, position ->
            entries.forEachIndexed { index, control -> key(control.getString("id")) {
                val targetRow = position?.takeIf { it.optInt("section", -1) == index }
                SearchTarget(targetRow != null && targetRow.isNull("row")) {
                    InspectorControl(timeline, control, enabled, send,
                        { error("Preference file controls require a native picker command") }, settings = true,
                        submitEditor = { command ->
                            if (command.optString("action") != "project_server_sign_in") model.settings.request(command)
                            else {
                                projectServerAccess()
                                val initial = model.settings.request(command).getJSONObject("project_server_sign_in")
                                val result = if (initial.getBoolean("pending")) {
                                    model.settings.snapshot.first {
                                        it?.getJSONObject("project_server_sign_in")?.getBoolean("pending") == false
                                    }!!.getJSONObject("project_server_sign_in")
                                } else initial
                                if (!result.isNull("error")) error(result.getString("error"))
                            }
                        }, discover = { command ->
                            projectServerAccess()
                            val lock = context.applicationContext.getSystemService(android.net.wifi.WifiManager::class.java)
                                ?.createMulticastLock("shrimply-project-discovery")
                            lock?.acquire()
                            try {
                                val initial = model.settings.request(command).getJSONObject("project_server_discovery")
                                if (!initial.optBoolean("pending")) initial
                                else model.settings.snapshot.first {
                                    it?.optJSONObject("project_server_discovery")?.optBoolean("pending") == false
                                }!!.getJSONObject("project_server_discovery")
                            } finally {
                                lock?.release()
                            }
                        }, searchRow = targetRow?.optInt("row", -1) ?: -1)
                }
            } }
        }
        PreferencesPage(
            title = title,
            backLabel = current?.getString("back_label") ?: tr("Back"),
            back = if (split && categoryId == null) null else ::finish,
            scrollable = !fontPage,
            containerColor = background,
            titleContent = if (searchModel == null) null else {
                { CategorySearchHeader(title, searchModel, query, { query = it }) }
            },
        ) {
            (failure ?: model.settings.failure)?.let { Text(it, Modifier.padding(horizontal = 16.dp), color = MaterialTheme.colorScheme.error) }
            when {
                current == null || fontPage && font == null -> LinearProgressIndicator(Modifier.fillMaxWidth())
                font != null -> FontPreferences(font, enabled, send)
                home && !query.isNullOrBlank() -> {
                    CategorySearchResults(current, enabled) { result ->
                        openPage(result.getString("category"), target = result)
                        query = null
                    }
                }
                home -> {
                    SettingsGroup(modifier = Modifier.selectableGroup()) {
                        pages.forEach { page ->
                            val id = page.getString("id")
                            val selected = split && id == model.settingsCategory
                            SettingsRow(page.getString("label"), page.getString("summary"), enabled,
                                modifier = Modifier
                                    .then(if (selected) Modifier.background(MaterialTheme.colorScheme.secondaryContainer) else Modifier)
                                    .selectable(selected = selected, enabled = enabled, role = Role.Button) { openPage(id) },
                                leading = { SettingsIcon(page) })
                        }
                    }
                    val about = current.getJSONObject("about")
                    SettingsGroup {
                        SettingsRow(about.getString("label"),
                            modifier = Modifier.clickable(role = Role.Button) {
                                startActivity(Intent(context, AboutActivity::class.java))
                            },
                            leading = { SettingsIcon(about) })
                    }
                }
                else -> controls(sections, target)
            }
        }
        current?.optJSONObject("server_config").takeIf { handlesPrompts }?.let { config ->
            val close = { send(config.getJSONObject("close_command")) }
            AlertDialog(onDismissRequest = close, title = { Text(config.getString("title")) },
                text = {
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                        failure?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                        controls(config.getJSONArray("controls").objects(), null)
                    }
                },
                confirmButton = { Button(onClick = close) { Text(config.getString("close_label")) } })
        }
        current?.optJSONObject("dialog").takeIf { handlesPrompts }?.let { dialog ->
            val close = { send(dialog.getJSONObject("command")) }
            AlertDialog(onDismissRequest = close, title = { Text(dialog.getString("title")) },
                text = { Text(dialog.getString("body")) },
                confirmButton = { TextButton(onClick = close) { Text(dialog.getString("close_label")) } })
        }
    }
}

@Composable
private fun SettingsTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val dark = isSystemInDarkTheme()
    val colors = remember(context, dark) { if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context) }
    MaterialTheme(colorScheme = colors, content = content)
}

@Composable
private fun SettingsIcon(entry: JSONObject) {
    Surface(
        Modifier.size(40.dp), shape = CircleShape,
        color = Color(android.graphics.Color.parseColor(entry.getString("color"))),
        contentColor = Color.White,
    ) {
        Box(contentAlignment = Alignment.Center) { Icon(iconVector(entry.getString("icon")), null, Modifier.size(20.dp)) }
    }
}

@Composable
internal fun SettingsGroup(
    title: String = "",
    modifier: Modifier = Modifier,
    headerAction: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 16.dp)) {
        if (title.isNotEmpty() || headerAction != null) {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f).padding(vertical = 8.dp),
                    color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall)
                headerAction?.invoke()
            }
        }
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)),
            verticalArrangement = Arrangement.spacedBy(2.dp), content = content)
    }
}

@Composable
internal fun SettingsList(control: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit, edit: (JSONObject) -> Unit) {
    val add = control.getJSONObject("add")
    val rows = control.getJSONArray("rows").objects()
    val selection = control.optString("selection")
    fun activate(action: JSONObject) {
        action.optJSONObject("editor")?.let(edit) ?: send(action.getJSONObject("command"))
    }
    val menuItems: @Composable (List<JSONObject>, () -> Unit) -> Unit = { actions, dismiss ->
        actions.forEach { action ->
            DropdownMenuItem(text = { Text(action.getString("label")) },
                enabled = enabled && action.optBoolean("enabled", true),
                onClick = { dismiss(); activate(action) })
        }
    }

    Column(if (selection == "radio") Modifier.selectableGroup() else Modifier,
        verticalArrangement = Arrangement.spacedBy(2.dp)) {
        rows.forEach { row ->
            val name = row.getString("label")
            val select = row.optJSONObject("select")
            val selected = row.optBoolean("selected")
            val selectionEnabled = enabled && row.optBoolean("enabled", true)
            val radio = select != null && selection == "radio"
            val checkbox = select != null && selection == "checkbox"
            val icon = row.optString("icon")
            val suffix = row.optJSONObject("suffix")
            key(name, suffix?.optString("icon")) {
                val leading: (@Composable () -> Unit)? = when {
                    radio -> { { RadioButton(selected, onClick = null, enabled = selectionEnabled) } }
                    checkbox -> { { Checkbox(selected, onCheckedChange = null, enabled = selectionEnabled) } }
                    icon.isNotEmpty() -> { { Icon(iconVector(icon), null, Modifier.size(20.dp)) } }
                    else -> null
                }
                SettingsRow(name, row.optString("subtitle"), enabled,
                    modifier = when {
                        radio && select != null -> Modifier.selectable(selected,
                            enabled = selectionEnabled, role = Role.RadioButton) { if (!selected) send(select) }
                        checkbox && select != null -> Modifier.toggleable(selected,
                            enabled = selectionEnabled, role = Role.Checkbox) { checked ->
                            send(JSONObject(select.toString()).put("value", checked))
                        }
                        else -> Modifier
                    },
                    leading = leading, trailing = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            suffix?.let { Icon(iconVector(it.getString("icon")), it.getString("label"), Modifier.size(20.dp)) }
                            AdaptiveMenuButton(enabled, icon = {
                                Icon(iconVector("view-more-symbolic"), control.getString("actions_label"), Modifier.size(20.dp))
                            }) { dismiss ->
                                val details = row.getJSONObject("details")
                                menuItems((details.optJSONArray("choices")?.objects() ?: listOf(details)) +
                                    row.getJSONObject("remove"), dismiss)
                            }
                        }
                    })
            }
        }
        val addButton: @Composable (() -> Unit) -> Unit = { open ->
            SettingsRow(add.getString("label"), enabled = enabled,
                modifier = Modifier.clickable(enabled = enabled, role = Role.Button, onClick = open),
                leading = { Icon(iconVector("list-add-symbolic"), null, Modifier.size(20.dp)) })
        }
        val choices = add.optJSONArray("choices")
        if (choices == null) addButton { activate(add) }
        else AdaptiveMenuAnchor(anchor = addButton) { dismiss ->
            Text(add.getString("body"), Modifier.widthIn(max = 320.dp).padding(12.dp))
            menuItems(choices.objects(), dismiss)
        }
    }
}

@Composable
internal fun ColumnScope.FontPreferences(model: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit) {
    var query by rememberSaveable(model.getString("id")) { mutableStateOf("") }
    val choices = model.getJSONArray("choices").objects()
    val list = rememberLazyListState()
    LaunchedEffect(model.getString("id"), query) {
        delay(model.getLong("search_delay_ms"))
        if (list.firstVisibleItemIndex != 0 || list.firstVisibleItemScrollOffset != 0) list.scrollToItem(0)
        send(JSONObject(model.getJSONObject("search").toString()).put("query", query))
    }
    LaunchedEffect(list, model.getJSONArray("choices").toString(), model.getLong("preview_revision")) {
        snapshotFlow { list.layoutInfo.visibleItemsInfo.let { items -> (items.firstOrNull()?.index ?: 0) to ((items.lastOrNull()?.index ?: -1) + 1) } }
            .distinctUntilChanged().collect { (start, end) -> send(JSONObject(model.getJSONObject("visible").toString()).put("start", start).put("end", end)) }
    }
    OutlinedTextField(query, { query = it }, singleLine = true, label = { Text(model.getString("search_label")) },
        modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp))
    if (model.getBoolean("busy")) LinearProgressIndicator(Modifier.fillMaxWidth())
    if (model.getString("status").isNotEmpty()) Text(model.getString("status"), Modifier.padding(horizontal = 24.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
    LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = list) {
        itemsIndexed(choices) { _, choice ->
            val name = choice.getString("label")
            val preview = choice.optString("preview_file").takeIf { !choice.isNull("preview_file") }
            val index = choice.getInt("preview_index")
            val family by produceState<FontFamily>(FontFamily.Default, preview, index) {
                value = FontFamily.Default
                if (preview != null) {
                    val typeface = withContext(Dispatchers.IO) {
                        runCatching { Typeface.Builder(preview).setTtcIndex(index).build() }.getOrNull()
                    }
                    if (typeface != null) value = FontFamily(typeface)
                }
            }
            Row(Modifier.fillMaxWidth().clickable(enabled = enabled) { send(choice.getJSONObject("command")) }
                .padding(start = 24.dp, end = 16.dp, top = 16.dp, bottom = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(name, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium,
                    fontFamily = family, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (choice.getBoolean("google")) GoogleFontIcon()
                RadioButton(choice.getBoolean("selected"), onClick = null, enabled = enabled)
            }
        }
    }
}

@Composable
internal fun GoogleFontIcon() {
    Icon(iconVector("cloud-symbolic"), tr("Google Fonts"), Modifier.size(14.dp),
        tint = MaterialTheme.colorScheme.onSurfaceVariant)
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PreferencesPage(
    title: String,
    backLabel: String = "",
    back: (() -> Unit)? = null,
    scrollable: Boolean = true,
    containerColor: Color = MaterialTheme.colorScheme.surfaceContainer,
    titleContent: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Scaffold(
        modifier = Modifier.fillMaxSize().background(containerColor).windowInsetsPadding(WindowInsets.safeDrawing),
        containerColor = containerColor,
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
        topBar = {
            TopAppBar(
                title = titleContent ?: { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                navigationIcon = {
                    if (back != null) IconButton(onClick = back) {
                        Icon(iconVector("go-previous-symbolic"), backLabel, Modifier.size(24.dp))
                    }
                },
                windowInsets = WindowInsets(0, 0, 0, 0),
                colors = TopAppBarDefaults.topAppBarColors(containerColor = containerColor),
            )
        },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)
            .then(if (scrollable) Modifier.verticalScroll(rememberScrollState()) else Modifier), content = content)
    }
}

@Composable
internal fun KeyboardShortcutsDialog(timeline: TimelineSession, dismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    var document by remember { mutableStateOf<JSONObject?>(null) }
    var failure by remember { mutableStateOf<String?>(null) }
    var editor by remember { mutableStateOf<JSONObject?>(null) }
    var confirmation by remember { mutableStateOf<JSONObject?>(null) }
    var saving by remember { mutableStateOf(false) }
    val requests = remember { Mutex() }
    suspend fun request(command: JSONObject) = requests.withLock {
        if (command.optString("action") != "category_search") failure = null
        document = timeline.request(JSONObject(command.toString()).put("op", "shortcut_settings"))
    }
    LaunchedEffect(timeline.identity) {
        try {
            request(JSONObject().put("action", "category_search").put("query", ""))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failure = error.message
        }
    }
    fun submit(command: JSONObject) {
        if (saving) return
        saving = true
        scope.launch {
            try {
                request(command)
                editor = null
                confirmation = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failure = error.message
            } finally {
                saving = false
            }
        }
    }
    CategorySettingsDialog(
        document, tr("Shortcuts"), failure.takeIf { editor == null }, dismiss,
        search = { command ->
            try {
                request(command)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failure = error.message
            }
        },
        action = { confirmation = it },
    ) { _, page, target, modifier ->
        Column(modifier.verticalScroll(rememberScrollState())) {
            page.getJSONArray("controls").objects().forEachIndexed { section, group ->
                val selected = target?.takeIf { it.optInt("section", -1) == section }
                SearchTarget(selected != null && selected.isNull("row")) {
                    SettingsGroup(group.optString("label")) {
                        group.getJSONArray("controls").objects().forEachIndexed { row, control ->
                            SearchTarget(selected?.optInt("row", -1) == row) {
                                val shortcut = control.getJSONObject("editor")
                                SettingsRow(control.getString("label"),
                                    modifier = Modifier.clickable(role = Role.Button) { editor = shortcut },
                                    trailing = { Text(control.getString("display")) })
                            }
                        }
                    }
                }
            }
        }
    }
    confirmation?.let { action ->
        AlertDialog(
            onDismissRequest = { if (!saving) confirmation = null },
            title = { Text(action.getString("title")) },
            text = { Text(action.getString("body")) },
            confirmButton = {
                val choice = action.getJSONArray("choices").getJSONObject(0)
                TextButton({ submit(choice.getJSONObject("command")) }, enabled = !saving) { Text(choice.getString("label")) }
            },
            dismissButton = { TextButton({ confirmation = null }, enabled = !saving) { Text(action.getString("close_label")) } },
        )
    }
    editor?.let { model ->
        ShortcutRecorder(model, failure, saving, { editor = null; failure = null }, ::submit)
    }
}

private fun JSONObject.searchCommand(query: String?): JSONObject =
    JSONObject(getJSONObject("command").toString()).put("query", query.orEmpty())

@Composable
private fun CategorySearchHeader(
    title: String, model: JSONObject?, query: String?, onQuery: (String?) -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        if (model != null && query == null) {
            IconButton({ onQuery("") }) {
                Icon(iconVector("system-search-symbolic"), model.getString("placeholder"))
            }
        }
        if (model != null && query != null) {
            val focus = remember { FocusRequester() }
            val keyboard = LocalSoftwareKeyboardController.current
            SearchInput(query, onQuery, true, model.getString("placeholder"), Modifier.weight(1f).focusRequester(focus))
            IconButton({ onQuery(null) }) {
                Icon(iconVector("window-close-symbolic"), tr("Close"))
            }
            LaunchedEffect(Unit) {
                focus.requestFocus()
                keyboard?.show()
            }
        } else {
            Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLarge)
        }
    }
}

@Composable
private fun CategorySearchResults(document: JSONObject, enabled: Boolean, open: (JSONObject) -> Unit) {
    val results = document.optJSONArray("search_results")?.objects() ?: return
    val pages = document.getJSONArray("controls").objects()
    if (results.isEmpty()) {
        Text(document.getJSONObject("search").getString("empty"), Modifier.padding(16.dp))
        return
    }
    results.forEach { result ->
        val page = pages.first { it.getString("id") == result.getString("category") }
        SettingsRow(result.getString("label"), result.optString("context"), enabled = enabled,
            modifier = Modifier.clickable(enabled = enabled, role = Role.Button) { open(result) },
            leading = { SettingsIcon(page) })
    }
}

@Composable
internal fun SearchTarget(active: Boolean, content: @Composable () -> Unit) {
    if (!active) {
        content()
        return
    }
    val target = remember { BringIntoViewRequester() }
    Box(Modifier.bringIntoViewRequester(target)) { content() }
    LaunchedEffect(Unit) {
        withFrameNanos {}
        target.bringIntoView()
    }
}

@Composable
internal fun CategorySettingsDialog(
    document: JSONObject?,
    title: String,
    failure: String?,
    dismiss: () -> Unit,
    search: suspend (JSONObject) -> Unit,
    action: (JSONObject) -> Unit = {},
    content: @Composable (String, JSONObject, JSONObject?, Modifier) -> Unit,
) {
    val pages = document?.optJSONArray("controls")?.objects().orEmpty()
    val searchModel = document?.optJSONObject("search")
    var query by rememberSaveable { mutableStateOf<String?>(null) }
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    var target by remember { mutableStateOf<JSONObject?>(null) }
    var hadQuery by remember { mutableStateOf(false) }
    LaunchedEffect(query, searchModel != null) {
        val hasQuery = !query.isNullOrBlank()
        if (searchModel != null && (hasQuery || hadQuery)) {
            hadQuery = true
            search(searchModel.searchCommand(query))
            hadQuery = hasQuery
        }
    }
    val current = pages.firstOrNull { it.optString("id") == selected } ?: pages.firstOrNull()
    val close = { if (query != null) query = null else dismiss() }
    SettingsDialog(close, dismiss, closeLabel = document?.optString("close_label") ?: tr("Close"), heading = {
        Box(Modifier.weight(1f)) {
            CategorySearchHeader(document?.optString("title") ?: title, searchModel, query, { query = it })
        }
        document?.optJSONObject("header_action")?.takeIf { query == null }?.let {
            TextButton({ action(it) }, enabled = it.optBoolean("enabled", true)) { Text(it.getString("label")) }
        }
    }) {
                failure?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                BoxWithConstraints(Modifier.fillMaxWidth().weight(1f, fill = false)) {
                    val wide = maxWidth >= 520.dp
                    val showingResults = !query.isNullOrBlank() && document != null
                    val navigation: @Composable (Modifier) -> Unit = { modifier ->
                        Column(modifier.verticalScroll(rememberScrollState()).selectableGroup()) {
                            if (showingResults && document != null) {
                                CategorySearchResults(document, true) { result ->
                                    selected = result.getString("category")
                                    target = result
                                    if (!wide) query = null
                                }
                            } else {
                                pages.forEach { page ->
                                    val active = page == current
                                    SettingsRow(page.getString("label"),
                                        modifier = Modifier.selectable(active, role = Role.Tab) {
                                            selected = page.getString("id")
                                            target = null
                                        },
                                        leading = { SettingsIcon(page) })
                                }
                            }
                        }
                    }
                    val details: @Composable (Modifier) -> Unit = { modifier ->
                        if (current != null) key(current.getString("id")) {
                            content(current.getString("id"), current, target, modifier)
                        }
                    }
                    if (wide) Row {
                        navigation(Modifier.width(220.dp))
                        details(Modifier.weight(1f))
                    } else if (showingResults) {
                        navigation(Modifier.fillMaxWidth())
                    } else Column {
                        var categoriesOpen by remember { mutableStateOf(false) }
                        Box {
                            TextButton({ categoriesOpen = true }, enabled = current != null) { Text(current?.optString("label").orEmpty()) }
                            DropdownMenu(categoriesOpen, { categoriesOpen = false }) {
                                pages.forEach { page ->
                                    DropdownMenuItem(text = { Text(page.getString("label")) }, onClick = {
                                        selected = page.getString("id")
                                        target = null
                                        categoriesOpen = false
                                    })
                                }
                            }
                        }
                        details(Modifier.fillMaxWidth().weight(1f, fill = false))
                    }
                }
    }
}

@Composable
internal fun SettingsDialog(
    dismiss: () -> Unit,
    close: () -> Unit = dismiss,
    closeLabel: String = tr("Close"),
    maxWidth: androidx.compose.ui.unit.Dp = 900.dp,
    heading: @Composable RowScope.() -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    androidx.compose.ui.window.Dialog(dismiss, properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.widthIn(max = maxWidth).fillMaxWidth(.94f).heightIn(max = 680.dp),
            shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainer) {
            Column(Modifier.padding(16.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    heading()
                    IconButton(close) { Icon(iconVector("window-close-symbolic"), closeLabel) }
                }
                content()
            }
        }
    }
}

@Composable
private fun ShortcutRecorder(model: JSONObject, failure: String?, saving: Boolean, dismiss: () -> Unit, submit: (JSONObject) -> Unit) {
    val focus = remember { FocusRequester() }
    var recorded by remember(model) { mutableStateOf<JSONObject?>(null) }
    AlertDialog(
        onDismissRequest = { if (!saving) dismiss() },
        title = { Text(model.getString("title")) },
        text = {
            Column(Modifier.focusRequester(focus).onPreviewKeyEvent { key ->
                val event = key.nativeKeyEvent
                if (event.action != KeyEvent.ACTION_DOWN || event.isSystem || event.keyCode in
                    listOf(KeyEvent.KEYCODE_ESCAPE, KeyEvent.KEYCODE_TAB, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER)) {
                    return@onPreviewKeyEvent false
                }
                val chord = JSONObject(NativeTimeline.recordShortcut(event.keyCode, event.shortcutCharacter(), event.shortcutModifiers()))
                if (chord.has("chord")) recorded = chord
                true
            }.focusable()) {
                Text(model.getString("instruction"))
                recorded?.let { Text(it.getString("label"), style = MaterialTheme.typography.titleMedium) }
                failure?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                for (name in listOf("clear", "reset")) {
                    val action = model.getJSONObject(name)
                    TextButton({ submit(action.getJSONObject("command")) }, enabled = !saving && action.getBoolean("enabled")) {
                        Text(action.getString("label"))
                    }
                }
            }
            LaunchedEffect(model) { focus.requestFocus() }
        },
        confirmButton = {
            TextButton(onClick = {
                recorded?.let {
                    submit(JSONObject(model.getJSONObject("command").toString()).put("chord", it.getString("chord")))
                }
            }, enabled = !saving && recorded != null) { Text(model.getString("confirm_label")) }
        },
        dismissButton = { TextButton(dismiss, enabled = !saving) { Text(model.getString("cancel_label")) } },
    )
}
