package dev.oxkey.ui

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AccountBalance
import androidx.compose.material.icons.filled.Code
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Flight
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Forum
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Mail
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.ShoppingCart
import androidx.compose.material.icons.filled.SportsEsports
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material.icons.filled.Work
import androidx.compose.ui.graphics.vector.ImageVector

/** Sidebar look of a group, as on the Mac (`GroupStyle.swift`): a symbol guessed from the name. */
enum class GroupSymbol(val icon: ImageVector) {
    Briefcase(Icons.Filled.Work),
    Person(Icons.Filled.Person),
    Bank(Icons.Filled.AccountBalance),
    Cart(Icons.Filled.ShoppingCart),
    Envelope(Icons.Filled.Mail),
    Chat(Icons.Filled.Forum),
    Code(Icons.Filled.Code),
    Server(Icons.Filled.Dns),
    Gamepad(Icons.Filled.SportsEsports),
    Airplane(Icons.Filled.Flight),
    House(Icons.Filled.Home),
    Wifi(Icons.Filled.Wifi),
    Download(Icons.Filled.Download),
    Folder(Icons.Filled.Folder),
}

private val rules: List<Pair<GroupSymbol, List<String>>> = listOf(
    GroupSymbol.Briefcase to listOf("work", "arbeit", "job", "office", "büro"),
    GroupSymbol.Person to listOf("personal", "privat", "private", "persönlich"),
    GroupSymbol.Bank to listOf("bank", "finance", "finanzen", "money", "geld"),
    GroupSymbol.Cart to listOf("shop", "einkauf"),
    GroupSymbol.Envelope to listOf("email", "mail"),
    GroupSymbol.Chat to listOf("social", "chat", "messenger"),
    GroupSymbol.Code to listOf("dev", "code", "github", "programming"),
    GroupSymbol.Server to listOf("server", "hosting", "cloud"),
    GroupSymbol.Gamepad to listOf("game", "gaming", "spiele"),
    GroupSymbol.Airplane to listOf("travel", "reisen", "urlaub"),
    GroupSymbol.House to listOf("home", "zuhause", "haus", "family", "familie"),
    GroupSymbol.Wifi to listOf("wifi", "wlan", "network", "netzwerk", "router"),
    GroupSymbol.Download to listOf("import"),
)

/** The first rule with a keyword that starts one of the name's words wins; no match is a folder. */
fun groupSymbol(name: String): GroupSymbol {
    val words = name.lowercase().split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
    return rules.firstOrNull { (_, keywords) -> words.any { w -> keywords.any { w.startsWith(it) } } }?.first
        ?: GroupSymbol.Folder
}

/** Index into `Palette.groupColors`. FNV-1a 32-bit: stable across launches, same as the Mac app. */
fun groupColorIndex(name: String): Int {
    var hash = 2166136261u
    for (byte in name.lowercase().toByteArray(Charsets.UTF_8)) hash = (hash xor byte.toUInt()) * 16777619u
    return (hash % 8u).toInt()
}
