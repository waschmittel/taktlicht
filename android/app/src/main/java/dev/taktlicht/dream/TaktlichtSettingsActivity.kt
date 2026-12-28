package dev.taktlicht.dream

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.text.InputType
import android.view.Gravity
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

        addLabel("Audio Source")
        val audioSpinner = addSpinner(
            listOf("Live Output Audio (Demo Fallback)", "Demo Groove Only"),
            if (current.forceDemo) 1 else 0,
        )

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

        // Auto-cycle interval in minutes (0 = off)
        addLabel("Auto-Cycle Interval (minutes, 0 = Off)")
        val cycleRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val cycleEnabledCheck = CheckBox(this).apply {
            text = "Cycle every"
            setTextColor(Color.WHITE)
            isChecked = current.autoCycleMinutes > 0
        }
        val cycleMinsInput = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_NUMBER
            setText((if (current.autoCycleMinutes > 0) current.autoCycleMinutes else 5).toString())
            setTextColor(Color.WHITE)
            isEnabled = current.autoCycleMinutes > 0
            minWidth = px(64)
        }
        val minsSuffix = TextView(this).apply {
            text = " min"
            setTextColor(Color.rgb(175, 182, 194))
        }
        cycleEnabledCheck.setOnCheckedChangeListener { _, checked ->
            cycleMinsInput.isEnabled = checked
        }
        cycleRow.addView(cycleEnabledCheck)
        cycleRow.addView(cycleMinsInput)
        cycleRow.addView(minsSuffix)
        root.addView(cycleRow)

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
                var mask = 0
                checkboxes.forEachIndexed { idx, cb ->
                    if (cb.isChecked) mask = mask or (1 shl idx)
                }
                val mins = if (cycleEnabledCheck.isChecked) {
                    (cycleMinsInput.text.toString().toIntOrNull() ?: 5).coerceIn(1, 1440)
                } else {
                    0
                }
                TaktlichtPrefs.save(
                    this@TaktlichtSettingsActivity,
                    TaktlichtConfig(
                        visualizer = visSpinner.selectedItemPosition.coerceAtLeast(0),
                        palette = palSpinner.selectedItemPosition.coerceAtLeast(0),
                        display = dispSpinner.selectedItemPosition.coerceAtLeast(0),
                        groove = grooveSpinner.selectedItemPosition.coerceAtLeast(0),
                        vuBands = (bandsSeek.progress + 8).coerceIn(8, 48),
                        forceDemo = audioSpinner.selectedItemPosition == 1,
                        autoCycleMinutes = mins,
                        cycleMask = if (mask == 0) TaktlichtNative.nativeAllVisualizersMask() else mask,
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
