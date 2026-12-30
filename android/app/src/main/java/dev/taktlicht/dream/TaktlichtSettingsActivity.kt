package dev.taktlicht.dream

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.provider.Settings
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.TextView

/**
 * Full configuration screen for both Android Daydream Screen Saver (`android:settingsActivity`)
 * and the standalone `TaktlichtActivity` app (long-press).
 */
class TaktlichtSettingsActivity : Activity() {
    private var notifAccessBtn: Button? = null

    override fun onResume() {
        super.onResume()
        updateNotifAccessButton()
    }

    private fun updateNotifAccessButton() {
        val granted = TaktlichtNowPlaying.hasNotificationAccess(this)
        notifAccessBtn?.text = if (granted) {
            "Notification Access (Now Playing): Granted ✓"
        } else {
            "Grant Notification Access (Track & Cover Art)"
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val current = TaktlichtPrefs.load(this)
        val visNames = (0 until TaktlichtNative.nativeVisualizerCount()).map {
            TaktlichtNative.nativeVisualizerName(it)
        }
        val palNames = (0 until TaktlichtNative.nativePaletteCount()).map {
            TaktlichtNative.nativePaletteName(it)
        }
        val dispNames = (0 until TaktlichtNative.nativeDisplayCount()).map {
            TaktlichtNative.nativeDisplayName(it)
        }
        val grooveNames = (0 until TaktlichtNative.nativeGrooveCount()).map {
            TaktlichtNative.nativeGrooveName(it)
        }

        val dp = resources.displayMetrics.density
        fun px(v: Int) = (v * dp).toInt()

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.BLACK)
            setPadding(px(20), px(20), px(20), px(24))
        }

        fun addHeading(text: String) {
            root.addView(
                TextView(this).apply {
                    this.text = text
                    textSize = 18f
                    setTextColor(Color.WHITE)
                    setPadding(0, px(8), 0, px(12))
                },
            )
        }

        fun addLabel(text: String): TextView {
            val tv = TextView(this).apply {
                this.text = text
                textSize = 13f
                setTextColor(Color.rgb(175, 182, 194))
                setPadding(0, px(10), 0, px(4))
            }
            root.addView(tv)
            return tv
        }

        fun addSpinner(items: List<String>, selected: Int): Spinner {
            val spinner = Spinner(this).apply {
                adapter = ArrayAdapter(
                    this@TaktlichtSettingsActivity,
                    android.R.layout.simple_spinner_dropdown_item,
                    items,
                )
                setSelection(selected.coerceIn(0, (items.size - 1).coerceAtLeast(0)))
            }
            root.addView(spinner)
            return spinner
        }

        addHeading("Taktlicht Configuration")

        addLabel("Visualizer")
        val visSpinner = addSpinner(visNames, current.visualizer)

        addLabel("Color Scheme")
        val palSpinner = addSpinner(palNames, current.palette)

        addLabel("Display Emulation")
        val dispSpinner = addSpinner(dispNames, current.display)

        val showNowPlayingCheck = CheckBox(this).apply {
            text = "Show Now Playing Strip (Track & 16×16 Cover Art)"
            textSize = 13f
            setTextColor(Color.WHITE)
            isChecked = current.showNowPlaying
        }
        root.addView(showNowPlayingCheck)

        val accessBtn = Button(this).apply {
            textSize = 12f
            setOnClickListener {
                startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
            }
        }
        notifAccessBtn = accessBtn
        updateNotifAccessButton()
        root.addView(accessBtn)

        val showWhenLockedCheck = CheckBox(this).apply {
            text = "Show over Lock Screen (keep awake while locked)"
            textSize = 13f
            setTextColor(Color.WHITE)
            isChecked = current.showWhenLocked
        }
        root.addView(showWhenLockedCheck)

        addLabel("Audio Source")
        val audioSpinner = addSpinner(
            listOf(
                "Device Audio (System Playback)",
                "Microphone (Room Audio)",
                "Demo Groove Only",
            ),
            current.audioSource,
        )

        val demoFallbackCheck = CheckBox(this).apply {
            text = "Demo Groove fallback when silent (off = OLED black / clock)"
            textSize = 13f
            setTextColor(Color.rgb(225, 230, 238))
            isChecked = current.demoFallbackOnSilence
        }
        root.addView(demoFallbackCheck)

        val autoLevelCheck = CheckBox(this).apply {
            text = "Auto-level input (music-safe boost for quiet audio & mic)"
            textSize = 13f
            setTextColor(Color.rgb(225, 230, 238))
            isChecked = current.autoLevelAudio
        }
        root.addView(autoLevelCheck)

        fun formatGainDb(db: Int): String = if (db > 0) "+$db dB" else "$db dB"
        val gainLabel = addLabel("Input Gain: ${formatGainDb(current.inputGainDb)}")
        val gainSeek = SeekBar(this).apply {
            max = 36 // -6..+30 dB
            progress = (current.inputGainDb + 6).coerceIn(0, 36)
            setOnSeekBarChangeListener(
                object : SeekBar.OnSeekBarChangeListener {
                    override fun onProgressChanged(sb: SeekBar?, p: Int, fromUser: Boolean) {
                        gainLabel.text = "Input Gain: ${formatGainDb(p - 6)}"
                    }
                    override fun onStartTrackingTouch(sb: SeekBar?) {}
                    override fun onStopTrackingTouch(sb: SeekBar?) {}
                },
            )
        }
        root.addView(gainSeek)

        addLabel("Demo Groove")
        val grooveSpinner = addSpinner(grooveNames, current.groove)

        val bandsLabel = addLabel("#00 VU Bands: ${current.vuBands}")
        val bandsSeek = SeekBar(this).apply {
            max = 40 // 8..48
            progress = (current.vuBands - 8).coerceIn(0, 40)
            setOnSeekBarChangeListener(
                object : SeekBar.OnSeekBarChangeListener {
                    override fun onProgressChanged(sb: SeekBar?, p: Int, fromUser: Boolean) {
                        bandsLabel.text = "#00 VU Bands: ${p + 8}"
                    }
                    override fun onStartTrackingTouch(sb: SeekBar?) {}
                    override fun onStopTrackingTouch(sb: SeekBar?) {}
                },
            )
        }
        root.addView(bandsSeek)

        // Auto-cycle mode (Off / Timer in minutes / Track Change via detected silence gap)
        addLabel("Auto-Cycle Visualizers")
        val cycleModeSpinner = addSpinner(
            listOf(
                "Off",
                "Every N minutes",
                "On Track Change (detected silence gap)",
            ),
            current.autoCycleMode,
        )

        val timerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = if (current.autoCycleMode == TaktlichtPrefs.CYCLE_TIMER) View.VISIBLE else View.GONE
        }
        val timerPrefix = TextView(this).apply {
            text = "Interval: "
            setTextColor(Color.rgb(175, 182, 194))
        }
        val cycleMinsInput = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_NUMBER
            setText(current.autoCycleMinutes.coerceIn(1, 1440).toString())
            setTextColor(Color.WHITE)
            minWidth = px(64)
        }
        val minsSuffix = TextView(this).apply {
            text = " min"
            setTextColor(Color.rgb(175, 182, 194))
        }
        timerRow.addView(timerPrefix)
        timerRow.addView(cycleMinsInput)
        timerRow.addView(minsSuffix)
        root.addView(timerRow)

        cycleModeSpinner.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, pos: Int, id: Long) {
                timerRow.visibility = if (pos == TaktlichtPrefs.CYCLE_TIMER) View.VISIBLE else View.GONE
            }
            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }

        // Color scheme cycling toggle + checklist
        val cyclePalettesCheck = CheckBox(this).apply {
            text = "Also cycle Color Schemes with Visualizer"
            textSize = 13f
            setTextColor(Color.WHITE)
            isChecked = current.cyclePalettes
        }
        root.addView(cyclePalettesCheck)

        val palCycleSection = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = if (current.cyclePalettes) View.VISIBLE else View.GONE
        }
        val palCycleHeader = TextView(this).apply {
            textSize = 13f
            setTextColor(Color.rgb(175, 182, 194))
            setPadding(0, px(6), 0, px(4))
        }
        palCycleSection.addView(palCycleHeader)

        val palPresetRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
        }
        val palCheckboxes = mutableListOf<CheckBox>()

        fun updatePalHeader() {
            val enabled = palCheckboxes.count { it.isChecked }
            palCycleHeader.text = "Color Schemes to Cycle Through ($enabled / ${palCheckboxes.size})"
        }

        fun applyPalMask(mask: Int) {
            val allMask = TaktlichtNative.nativeAllPalettesMask()
            val effective = if ((mask and allMask) == 0) allMask else (mask and allMask)
            palCheckboxes.forEachIndexed { idx, cb ->
                cb.isChecked = (effective and (1 shl idx)) != 0
            }
            updatePalHeader()
        }

        fun addPalPresetButton(title: String, onClick: () -> Unit) {
            palPresetRow.addView(
                Button(this).apply {
                    text = title
                    textSize = 11f
                    setOnClickListener { onClick() }
                },
            )
        }
        addPalPresetButton("All") { applyPalMask(TaktlichtNative.nativeAllPalettesMask()) }
        addPalPresetButton("Current") { applyPalMask(1 shl palSpinner.selectedItemPosition.coerceAtLeast(0)) }
        palCycleSection.addView(palPresetRow)

        palNames.forEachIndexed { idx, name ->
            val cb = CheckBox(this).apply {
                text = name
                textSize = 13f
                setTextColor(Color.rgb(225, 230, 238))
                isChecked = (current.paletteCycleMask and (1 shl idx)) != 0
                setOnClickListener {
                    if (palCheckboxes.none { it.isChecked }) {
                        isChecked = true
                    }
                    updatePalHeader()
                }
            }
            palCheckboxes.add(cb)
            palCycleSection.addView(cb)
        }
        updatePalHeader()
        root.addView(palCycleSection)

        cyclePalettesCheck.setOnCheckedChangeListener { _, checked ->
            palCycleSection.visibility = if (checked) View.VISIBLE else View.GONE
        }

        // Visualizer cycle checklist
        val cycleHeader = addLabel("Visualizers to Cycle Through")
        val presetRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
        }
        val checkboxes = mutableListOf<CheckBox>()

        fun updateHeader() {
            val enabled = checkboxes.count { it.isChecked }
            cycleHeader.text = "Visualizers to Cycle Through ($enabled / ${checkboxes.size})"
        }

        fun applyMask(mask: Int) {
            val allMask = TaktlichtNative.nativeAllVisualizersMask()
            val effective = if ((mask and allMask) == 0) allMask else (mask and allMask)
            checkboxes.forEachIndexed { idx, cb ->
                cb.isChecked = (effective and (1 shl idx)) != 0
            }
            updateHeader()
        }

        fun addPresetButton(title: String, onClick: () -> Unit) {
            presetRow.addView(
                Button(this).apply {
                    text = title
                    textSize = 11f
                    setOnClickListener { onClick() }
                },
            )
        }
        addPresetButton("All") { applyMask(TaktlichtNative.nativeAllVisualizersMask()) }
        addPresetButton("Clocks") { applyMask(TaktlichtNative.nativeClocksMask()) }
        addPresetButton("Audio") { applyMask(TaktlichtNative.nativeAudioOnlyMask()) }
        addPresetButton("Current") { applyMask(1 shl visSpinner.selectedItemPosition.coerceAtLeast(0)) }
        root.addView(presetRow)

        visNames.forEachIndexed { idx, name ->
            val cb = CheckBox(this).apply {
                text = name
                textSize = 13f
                setTextColor(Color.rgb(225, 230, 238))
                isChecked = (current.cycleMask and (1 shl idx)) != 0
                setOnClickListener {
                    if (checkboxes.none { it.isChecked }) {
                        isChecked = true
                    }
                    updateHeader()
                }
            }
            checkboxes.add(cb)
            root.addView(cb)
        }
        updateHeader()

        val saveBtn = Button(this).apply {
            text = "Save & Close"
            setOnClickListener {
                var visMask = 0
                checkboxes.forEachIndexed { idx, cb ->
                    if (cb.isChecked) visMask = visMask or (1 shl idx)
                }
                var palMask = 0
                palCheckboxes.forEachIndexed { idx, cb ->
                    if (cb.isChecked) palMask = palMask or (1 shl idx)
                }
                val mins = (cycleMinsInput.text.toString().toIntOrNull() ?: 5).coerceIn(1, 1440)
                TaktlichtPrefs.save(
                    this@TaktlichtSettingsActivity,
                    TaktlichtConfig(
                        visualizer = visSpinner.selectedItemPosition.coerceAtLeast(0),
                        palette = palSpinner.selectedItemPosition.coerceAtLeast(0),
                        display = dispSpinner.selectedItemPosition.coerceAtLeast(0),
                        groove = grooveSpinner.selectedItemPosition.coerceAtLeast(0),
                        vuBands = (bandsSeek.progress + 8).coerceIn(8, 48),
                        audioSource = audioSpinner.selectedItemPosition.coerceIn(
                            TaktlichtPrefs.AUDIO_DEVICE,
                            TaktlichtPrefs.AUDIO_DEMO,
                        ),
                        demoFallbackOnSilence = demoFallbackCheck.isChecked,
                        autoCycleMode = cycleModeSpinner.selectedItemPosition.coerceIn(
                            TaktlichtPrefs.CYCLE_OFF,
                            TaktlichtPrefs.CYCLE_TRACK_CHANGE,
                        ),
                        autoCycleMinutes = mins,
                        cycleMask = if (visMask == 0) TaktlichtNative.nativeAllVisualizersMask() else visMask,
                        cyclePalettes = cyclePalettesCheck.isChecked,
                        paletteCycleMask = if (palMask == 0) TaktlichtNative.nativeAllPalettesMask() else palMask,
                        showNowPlaying = showNowPlayingCheck.isChecked,
                        showWhenLocked = showWhenLockedCheck.isChecked,
                        inputGainDb = (gainSeek.progress - 6).coerceIn(-6, 30),
                        autoLevelAudio = autoLevelCheck.isChecked,
                    ),
                )
                finish()
            }
        }
        root.addView(saveBtn)

        val scroll = ScrollView(this).apply {
            setBackgroundColor(Color.BLACK)
            addView(root)
        }
        setContentView(scroll)
    }
}
