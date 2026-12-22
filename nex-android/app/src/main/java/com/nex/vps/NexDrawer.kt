package com.nex.vps

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DrawerState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationDrawerItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.nex.vps.ui.theme.NexColors
import kotlinx.coroutines.launch

class DrawerEntry(val label: String, val selected: Boolean, val onClick: () -> Unit)

/** Menu hamburger. Dibuka lewat tombol ☰ atau geser dari tepi kiri. */
@Composable
fun NexDrawer(state: DrawerState, entries: List<DrawerEntry>, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    BackHandler(enabled = state.isOpen) { scope.launch { state.close() } }
    ModalNavigationDrawer(
        drawerState = state,
        drawerContent = {
            ModalDrawerSheet(drawerContainerColor = NexColors.BackgroundDeep) {
                Column(modifier = Modifier.verticalScroll(rememberScrollState()).padding(12.dp)) {
                    Text(
                        "NEX VPS",
                        color = NexColors.TextPrimary,
                        style = MaterialTheme.typography.headlineSmall,
                        modifier = Modifier.padding(12.dp)
                    )
                    entries.forEach { entry ->
                        NavigationDrawerItem(
                            label = { Text(entry.label) },
                            selected = entry.selected,
                            onClick = {
                                scope.launch { state.close() }
                                entry.onClick()
                            }
                        )
                    }
                }
            }
        },
        content = content
    )
}
