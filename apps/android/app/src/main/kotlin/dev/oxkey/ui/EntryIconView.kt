package dev.oxkey.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp
import dev.oxkey.session.VaultSession
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.EntryIcon

/**
 * An entry's icon: the image stored in the database, else a graphite tile with the title's first
 * letter in orange (as on the Mac). KeePass' built-in icons are not drawn yet.
 */
@Composable
fun EntryIconView(icon: EntryIcon, title: String, session: VaultSession, size: Dp, modifier: Modifier = Modifier) {
    val image by produceState<ImageBitmap?>(null, icon) {
        value = (icon as? EntryIcon.Custom)?.let { custom ->
            withContext(Dispatchers.Default) {
                session.customIcon(custom.id)?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
            }
        }
    }
    val bitmap = image
    if (bitmap != null) {
        Image(bitmap, contentDescription = null, modifier = modifier.size(size).clip(RoundedCornerShape(size / 4)))
    } else {
        val letter = title.firstOrNull { it.isLetter() }?.uppercase() ?: "•"
        Box(
            modifier.size(size).clip(RoundedCornerShape(size / 4)).background(Color(0xFF3A3A42)),
            contentAlignment = Alignment.Center,
        ) {
            Text(letter, color = Color(0xFFFF9A4D), fontSize = (size.value * 0.5f).sp, fontWeight = FontWeight.SemiBold)
        }
    }
}
