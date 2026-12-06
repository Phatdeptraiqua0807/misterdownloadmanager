package com.misterdownloadmanager.android

import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView

/**
 * The browser's look: MDM's phone colours and sizes, the app's design tokens (`@color/mdm_*`,
 * tools/android/phone-tokens.py), light or dark as the phone is.
 */
class Tokens(val context: Context) {
    val dark = (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
        Configuration.UI_MODE_NIGHT_YES

    private fun c(id: Int) = context.getColor(id)

    // The design tokens (res/values/mdm_tokens.xml and colors.xml, values-night for dark),
    // written by tools/android/phone-tokens.py from phonekit.rs and palette.rs.
    val window = c(R.color.mdm_page)
    val surface = c(R.color.mdm_surface)
    val sheet = c(R.color.mdm_container)
    val line = c(R.color.mdm_outline_variant)
    val grid = c(R.color.mdm_container_high)
    val text = c(R.color.mdm_on_surface)
    val muted = c(R.color.mdm_on_surface_variant)
    val accent = c(R.color.mdm_primary)
    val accentText = c(R.color.mdm_primary_text)
    val onAccent = c(R.color.mdm_on_primary)
    val field = c(R.color.mdm_container)
    val secondary = c(R.color.mdm_secondary_container)
    val go = c(R.color.mdm_go)
    val onGo = c(R.color.mdm_on_go)
    val warn = c(R.color.mdm_error)
    val handle = c(R.color.mdm_outline)

    fun dp(v: Float): Int = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, context.resources.displayMetrics).toInt()
    fun dp(v: Int): Int = dp(v.toFloat())

    /** A pressed state (M3's 10 % layer) over `shape`'s area. */
    fun ripple(content: Drawable?, mask: Drawable? = null): RippleDrawable =
        RippleDrawable(ColorStateList.valueOf((text and 0x00FFFFFF) or 0x1A000000), content, mask ?: GradientDrawable().apply { setColor(-1) })

    fun round(fill: Int, radiusDp: Float, stroke: Int? = null): GradientDrawable = GradientDrawable().apply {
        setColor(fill)
        cornerRadius = dp(radiusDp).toFloat()
        if (stroke != null) setStroke(dp(1), stroke)
    }

    fun label(textValue: String, sp: Float = 16f, color: Int = text, bold: Boolean = false): TextView =
        TextView(context).apply {
            text = textValue
            setTextColor(color)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
            if (bold) setTypeface(typeface, android.graphics.Typeface.BOLD)
            // Aligned as the interface reads (right in Arabic), whatever the text's own script.
            textAlignment = View.TEXT_ALIGNMENT_VIEW_START
        }

    /** A 48 dp icon button, labelled for TalkBack. */
    fun iconButton(glyph: Glyph.Kind, description: String, tint: Int = text, onClick: () -> Unit): ImageButton =
        ImageButton(context).apply {
            setImageDrawable(Glyph(glyph, tint, dp(24)))
            contentDescription = description
            background = ripple(null, GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(-1) })
            minimumWidth = dp(48)
            minimumHeight = dp(48)
            setPadding(dp(12), dp(12), dp(12), dp(12))
            setOnClickListener { onClick() }
            tooltipText = description
        }

    /** A sheet's or a page's row: an icon, a label, an optional summary and an end view; 56 dp at least. */
    fun row(glyph: Glyph.Kind?, title: String, summary: String? = null, end: View? = null, onClick: (() -> Unit)?): LinearLayout =
        LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(if (summary == null) 56 else 72)
            setPaddingRelative(dp(16), dp(8), dp(16), dp(8))
            if (onClick != null) {
                background = ripple(null)
                setOnClickListener { onClick() }
            }
            if (glyph != null) {
                addView(android.widget.ImageView(context).apply {
                    setImageDrawable(Glyph(glyph, muted, dp(24)))
                    importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
                }, LinearLayout.LayoutParams(dp(24), dp(24)).apply { marginEnd = dp(16) })
            }
            val texts = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
            texts.addView(label(title, 16f))
            if (summary != null) texts.addView(label(summary, 14f, muted))
            addView(texts, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            if (end != null) addView(end)
        }

    /**
     * The app's switch (phonekit's `switch`, drawn the same): a 52 × 32 dp track, off in the
     * high container with the outline and a small grey thumb, on in the accent with a large
     * thumb carrying a check. Not tappable itself: its row is.
     */
    fun switchView(on: Boolean, enabled: Boolean = true): View = object : View(context) {
        private val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
        init {
            isClickable = false
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            alpha = if (enabled) 1f else 0.38f
        }
        override fun onMeasure(w: Int, h: Int) = setMeasuredDimension(dp(52) + dp(8), dp(32))
        override fun onDraw(c: android.graphics.Canvas) {
            val d = resources.displayMetrics.density
            val l = 0f; val t = 0f; val r = 52 * d; val b = 32 * d
            val rad = 16 * d
            paint.style = android.graphics.Paint.Style.FILL
            paint.color = if (on) accent else grid
            c.drawRoundRect(l, t, r, b, rad, rad, paint)
            if (!on) {
                paint.style = android.graphics.Paint.Style.STROKE
                paint.strokeWidth = 2 * d
                paint.color = handle
                c.drawRoundRect(l + d, t + d, r - d, b - d, rad - d, rad - d, paint)
            }
            val rtl = layoutDirection == View.LAYOUT_DIRECTION_RTL
            val atEnd = on != rtl
            val cx = if (atEnd) r - rad else l + rad
            val cy = b / 2
            paint.style = android.graphics.Paint.Style.FILL
            paint.color = if (on) onAccent else handle
            c.drawCircle(cx, cy, (if (on) 12 else 8) * d, paint)
            if (on) {
                paint.style = android.graphics.Paint.Style.STROKE
                paint.strokeWidth = 2 * d
                paint.strokeCap = android.graphics.Paint.Cap.ROUND
                paint.color = accent
                c.drawLine(cx - 4 * d, cy, cx - d, cy + 3 * d, paint)
                c.drawLine(cx - d, cy + 3 * d, cx + 4.5f * d, cy - 3.5f * d, paint)
            }
        }
    }

    fun matchWrap() = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
    fun frameMatch() = FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
}

/**
 * The browser's icons, MDM's own: vector drawables (res/drawable/glyph_*.xml) on a 24-unit grid
 * with 2-unit round strokes, as the app's own icons are drawn (crates/app/src/phone.rs, Ico),
 * in one colour, mirrored for right-to-left where they point (Back, Forward). Android draws a
 * vector drawable through its own cached picture of it, smooth at any density and on any
 * graphics driver (paths drawn straight onto a scaled canvas lost their smoothing on some, and
 * the reload arrow's head was off its circle).
 */
class Glyph(private val kind: Kind, color: Int, private val size: Int) : Drawable() {
    enum class Kind(val res: Int) {
        BACK(R.drawable.glyph_back), FORWARD(R.drawable.glyph_forward), RELOAD(R.drawable.glyph_reload),
        STOP(R.drawable.glyph_close), HOME(R.drawable.glyph_home), TABS(R.drawable.glyph_tabs),
        MENU(R.drawable.glyph_menu), LOCK(R.drawable.glyph_lock), UNLOCKED(R.drawable.glyph_unlocked),
        SHIELD(R.drawable.glyph_shield), SHIELD_OFF(R.drawable.glyph_shield_off), CLOSE(R.drawable.glyph_close),
        ADD(R.drawable.glyph_add), SHARE(R.drawable.glyph_share), FIND(R.drawable.glyph_search),
        DESKTOP(R.drawable.glyph_desktop), EXTERNAL(R.drawable.glyph_external), DOWNLOAD(R.drawable.glyph_download),
        HISTORY(R.drawable.glyph_history), SETTINGS(R.drawable.glyph_settings), VIDEO(R.drawable.glyph_video),
        PRIVATE(R.drawable.glyph_private), GRID(R.drawable.glyph_grid), LIST(R.drawable.glyph_list),
        COPY(R.drawable.glyph_copy), UP(R.drawable.glyph_up), DOWN(R.drawable.glyph_down),
        MDM(R.drawable.glyph_download), SEARCH(R.drawable.glyph_search), WARN(R.drawable.glyph_warn),
        GLOBE(R.drawable.glyph_globe), QUEUES(R.drawable.glyph_queues), SLIDERS(R.drawable.glyph_sliders),
        CHECK(R.drawable.glyph_check),
    }

    /** The icon's own drawable, in `color`. */
    private val vector: Drawable = requireNotNull(androidx.appcompat.content.res.AppCompatResources.getDrawable(Browser.context, kind.res)) {
        "the browser's icon $kind"
    }.mutate().apply { setTint(color) }

    override fun getIntrinsicWidth() = size
    override fun getIntrinsicHeight() = size
    override fun isAutoMirrored() = vector.isAutoMirrored

    override fun onLayoutDirectionChanged(layoutDirection: Int): Boolean {
        vector.layoutDirection = layoutDirection
        return true
    }

    override fun draw(canvas: Canvas) {
        // Square, centred in its bounds, as wide as the narrower side.
        val b = bounds
        val side = minOf(b.width(), b.height())
        val left = b.left + (b.width() - side) / 2
        val top = b.top + (b.height() - side) / 2
        vector.setBounds(left, top, left + side, top + side)
        vector.layoutDirection = layoutDirection
        vector.draw(canvas)
    }

    override fun setAlpha(alpha: Int) {
        vector.alpha = alpha
        invalidateSelf()
    }

    override fun setColorFilter(colorFilter: ColorFilter?) {
        vector.colorFilter = colorFilter
        invalidateSelf()
    }

    @Deprecated("Drawable's own", ReplaceWith("PixelFormat.TRANSLUCENT"))
    override fun getOpacity() = PixelFormat.TRANSLUCENT
}

/**
 * The loader rule (rd/android/ui-research/GUIDE.md): a wait shows its loader only after 300 ms,
 * so a quick page shows none, and once shown keeps it 500 ms at least, so it never flashes.
 */
class LoaderGate(private val view: View) {
    private var shownAt = 0L
    private var wanted = false
    private val show = Runnable {
        if (wanted) {
            view.visibility = View.VISIBLE
            shownAt = System.currentTimeMillis()
        }
    }
    private val hide = Runnable { if (!wanted) view.visibility = View.GONE }

    fun set(on: Boolean) {
        if (on == wanted) return
        wanted = on
        view.removeCallbacks(show)
        view.removeCallbacks(hide)
        if (on) {
            if (view.visibility != View.VISIBLE) view.postDelayed(show, 300)
        } else if (view.visibility == View.VISIBLE) {
            val left = 500 - (System.currentTimeMillis() - shownAt)
            if (left > 0) view.postDelayed(hide, left) else view.visibility = View.GONE
        }
    }
}

/**
 * How the app's screen and the browser's pass to each other (crates/app/src/phonebrowser.rs's
 * `Entry`), the app's own pages' motion (phonekit.rs's `push_motion`) in Android's activity
 * animations (res/anim): forward pushes in from the trailing side (the right; the left right to
 * left), Back reverses that push, and another of the app's sections (the bottom bar) fades in
 * with no push at all.
 */
enum class Motion {
    /** One of the app's sections: a cross-fade, and Back from it the same. */
    SECTION,
    /** Forward: pushed in from the trailing side; its Back reverses the push. */
    PUSH,
    /** Back to the screen a push left: the push reversed. */
    RETURN;

    /** Its enter and exit animations for an activity coming to the front this way. */
    fun anims(rtl: Boolean): Pair<Int, Int> = when (this) {
        SECTION -> R.anim.section_in to R.anim.section_hold
        PUSH -> if (rtl) R.anim.push_in_rtl to R.anim.push_under_rtl else R.anim.push_in to R.anim.push_under
        RETURN -> if (rtl) R.anim.back_under_rtl to R.anim.back_out_rtl else R.anim.back_under to R.anim.back_out
    }

    /** The options for starting an activity this way. */
    fun options(context: android.content.Context, rtl: Boolean): android.os.Bundle {
        val (enter, exit) = anims(rtl)
        return android.app.ActivityOptions.makeCustomAnimation(context, enter, exit).toBundle()
    }

    /** `activity` finished going back this way: a section fades out, a push is reversed. */
    fun finish(activity: android.app.Activity, rtl: Boolean) {
        val (enter, exit) = when (this) {
            SECTION -> R.anim.section_hold to R.anim.section_out
            PUSH, RETURN -> RETURN.anims(rtl)
        }
        close(activity, enter, exit)
    }

    /**
     * `activity` finished to show the screen under it as if that screen came this way: the
     * browser leaving for MDM's screen, which is under it (another section: a fade; Download
     * video, Add link: a push). Starting MDM's screen again instead (it is the task's root,
     * singleTask) ended the browser with no motion at all.
     */
    fun reveal(activity: android.app.Activity, rtl: Boolean) {
        val (enter, exit) = when (this) {
            SECTION -> R.anim.section_hold to R.anim.section_out
            PUSH -> anims(rtl)
            RETURN -> RETURN.anims(rtl)
        }
        close(activity, enter, exit)
    }

    private fun close(activity: android.app.Activity, enter: Int, exit: Int) {
        if (android.os.Build.VERSION.SDK_INT >= 34) {
            // Set before it finishes (Android 14's own way).
            activity.overrideActivityTransition(android.app.Activity.OVERRIDE_TRANSITION_CLOSE, enter, exit)
            activity.finish()
        } else {
            activity.finish()
            @Suppress("DEPRECATION")
            activity.overridePendingTransition(enter, exit)
        }
    }

    companion object {
        const val EXTRA = "com.misterdownloadmanager.android.BROWSER_MOTION"

        /** `name` as the app says it (`section`, `push`, `return`); a push when unknown. */
        fun of(name: String?): Motion = when (name) {
            "section" -> SECTION
            "return" -> RETURN
            else -> PUSH
        }
    }
}
