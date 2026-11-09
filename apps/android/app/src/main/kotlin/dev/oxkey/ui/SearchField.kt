package dev.oxkey.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.oxkey.ui.theme.Palette

/**
 * The search field of the browse screen: a quiet 36 dp pill inside a 48 dp touch target.
 * Material's text fields are at least 56 dp tall, so this is a `BasicTextField`.
 * The tag `search` sits on the editable node, `search-field` on the touch target, `search-pill` on the pill.
 */
@Composable
fun SearchField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier) {
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(12.dp)
    Box(
        modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .testTag("search-field")
            // a tap anywhere in the 48 dp row focuses the field; no ripple, no extra button role for TalkBack
            .pointerInput(Unit) { detectTapGestures { focus.requestFocus() } },
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .height(36.dp)
                .testTag("search-pill")
                .background(if (focused) Palette.fieldFocused else Palette.field, shape)
                .border(1.dp, if (focused) Palette.accent.copy(alpha = 0.55f) else Color.Transparent, shape)
                .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                Icons.Filled.Search,
                contentDescription = null,
                tint = if (focused) Palette.accent else Palette.onSurfaceMuted.copy(alpha = 0.7f),
                modifier = Modifier.size(18.dp),
            )
            Box(Modifier.weight(1f).padding(start = 10.dp), contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty()) {
                    // 80 % of the muted text colour keeps 4.8:1 on the field fill (75 % would drop to 4.4:1)
                    Text(
                        "Search",
                        style = MaterialTheme.typography.bodyMedium,
                        color = Palette.onSurfaceMuted.copy(alpha = 0.8f),
                        modifier = Modifier.clearAndSetSemantics {},
                    )
                }
                BasicTextField(
                    value = value,
                    onValueChange = onValueChange,
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = Palette.onSurface),
                    cursorBrush = SolidColor(Palette.accent),
                    modifier = Modifier
                        .fillMaxWidth()
                        .testTag("search")
                        .focusRequester(focus)
                        .onFocusChanged { focused = it.isFocused }
                        .semantics { contentDescription = "Search" },
                )
            }
        }
    }
}
