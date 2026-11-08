package dev.oxkey.ui

import androidx.compose.animation.AnimatedVisibilityScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.BoundsTransform
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionScope
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier

/**
 * The app's motion in one place: everything moves with the same two curves (decelerate in,
 * accelerate out) so screens, lists and dialogs feel like one system.
 */
object Motion {
    val Decelerate = CubicBezierEasing(0.05f, 0.7f, 0.1f, 1f)
    val Accelerate = CubicBezierEasing(0.3f, 0f, 0.8f, 0.15f)

    /** Shared elements glide over the same time as the screen around them. */
    val Glide = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    const val GLIDE_MS = 460

    /** Sideways step into a deeper level (or back out): a short slide with a quick cross-fade. */
    fun step(forward: Boolean): ContentTransform {
        val dir = if (forward) 1 else -1
        return (slideInHorizontally(tween(380, easing = Decelerate)) { it / 6 * dir } + fadeIn(tween(260, delayMillis = 60)))
            .togetherWith(slideOutHorizontally(tween(260, easing = Accelerate)) { -it / 10 * dir } + fadeOut(tween(140)))
    }

    /** Opening an entry: the icon and title travel (shared elements), the rest rises in softly. */
    fun open(): ContentTransform =
        (fadeIn(tween(280, delayMillis = 120)) + slideInVertically(tween(460, easing = Glide)) { it / 28 })
            .togetherWith(fadeOut(tween(200)))

    /** Back from an entry: the list comes back while the shared elements fly home. */
    fun close(): ContentTransform = fadeIn(tween(260, delayMillis = 120)).togetherWith(fadeOut(tween(160)))

    /** Unlocking: the lock screen settles back and fades while the vault rises in. */
    fun unlock(): ContentTransform =
        (fadeIn(tween(420, delayMillis = 120)) + slideInVertically(tween(520, easing = Glide)) { it / 20 } + scaleIn(tween(520, easing = Glide), initialScale = 0.97f))
            .togetherWith(fadeOut(tween(220)) + scaleOut(tween(260, easing = Accelerate), targetScale = 0.96f))

    /** The editor rises over the screen like a sheet and leaves downwards. */
    fun sheetIn(): ContentTransform =
        (slideInVertically(tween(440, easing = Decelerate)) { it / 7 } + fadeIn(tween(280)))
            .togetherWith(fadeOut(tween(110)))

    fun sheetOut(): ContentTransform =
        fadeIn(tween(240, delayMillis = 60))
            .togetherWith(slideOutVertically(tween(280, easing = Accelerate)) { it / 7 } + fadeOut(tween(220)))
}

/** Where we are inside a vault's group tree. */
internal sealed interface Destination {
    data object AllEntries : Destination
    data class Group(val id: String) : Destination
}

/**
 * The browse screen's state, kept above it so opening an entry and coming back leaves the list
 * where it was (same group, same search). It goes away with the unlocked vault.
 */
class BrowseNav {
    internal var stack by mutableStateOf(emptyList<Destination>())
    var query by mutableStateOf("")

    /** The row the user tapped (entry id and list position); only it takes part in the shared-element move. */
    var tapped by mutableStateOf<Pair<String, Int>?>(null)
}

/** What a screen needs to join a shared-element transition. Null where there is none (tests, previews). */
@OptIn(ExperimentalSharedTransitionApi::class)
class SharedScopes(val transition: SharedTransitionScope, val visibility: AnimatedVisibilityScope)

val LocalShared = compositionLocalOf<SharedScopes?> { null }

/** Marks this element as the same thing on two screens, so it moves between them instead of cutting. */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun Modifier.sharedEntry(key: String, enabled: Boolean = true, bounds: Boolean = false): Modifier {
    val shared = LocalShared.current
    if (shared == null || !enabled) return this
    return with(shared.transition) {
        val state = rememberSharedContentState(key)
        val glide = BoundsTransform { _, _ -> tween(Motion.GLIDE_MS, easing = Motion.Glide) }
        if (bounds) sharedBounds(state, shared.visibility, boundsTransform = glide)
        else sharedElement(state, shared.visibility, boundsTransform = glide)
    }
}
