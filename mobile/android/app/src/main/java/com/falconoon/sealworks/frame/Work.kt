package com.falconoon.sealworks.frame

import android.provider.Settings
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** The page posts how far it is a few times a second; the bar glides between. */
@Composable
internal fun WorkBar(progress: Double, color: Color, modifier: Modifier = Modifier) {
    val at by animateFloatAsState(progress.toFloat().coerceIn(0f, 1f), tween(400, easing = LinearEasing), label = "work")
    LinearProgressIndicator(progress = { at }, modifier.fillMaxWidth(), color = color, trackColor = color.copy(alpha = 0.18f), gapSize = 0.dp, drawStopIndicator = {})
}

/** Turns even where the system's animations are off, slower: it is the one sign that the work isn't stuck. */
@Composable
private fun Spinner() {
    val still = ((LocalContext.current.contentResolver).let { Settings.Global.getFloat(it, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) }) == 0f
    val turn = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(still) {
        val turnNanos = if (still) 1_400_000_000L else 800_000_000L
        while (true) withFrameNanos { turn.floatValue = (it % turnNanos) * 360f / turnNanos }
    }
    CircularProgressIndicator(progress = { 0.72f }, Modifier.size(18.dp).graphicsLayer { rotationZ = turn.floatValue }, strokeWidth = 2.5.dp, trackColor = Color.Transparent, gapSize = 0.dp)
}

/** Work under way (the page's workView): the page being read with a light passing over it, how far, and what is known so far. */
@Composable
internal fun WorkView(node: PanelNode) {
    val cs = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(vertical = 16.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        if (node.src != null) {
            // where animations are off this rests past the page's end, out of sight
            val pass by rememberInfiniteTransition(label = "scan").animateFloat(-0.4f, 1f, infiniteRepeatable(tween(1900), RepeatMode.Restart), label = "scan")
            Thumb(node.src, Modifier.height(200.dp).clip(RoundedCornerShape(6.dp)).drawWithContent {
                drawContent()
                val h = size.height * 0.36f; val top = size.height * pass
                drawRect(Brush.verticalGradient(listOf(Color.Transparent, cs.primary.copy(alpha = 0.3f)), top, top + h), Offset(0f, top), Size(size.width, h))
            })
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Spinner()
            Text(node.text ?: "", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
        }
        if (node.num != null) WorkBar(node.num, cs.primary, Modifier.widthIn(max = 320.dp))
        // keeps its room before there is anything to say, so nothing jumps
        Text(node.hint ?: "", style = MaterialTheme.typography.bodyMedium, color = cs.onSurfaceVariant, modifier = Modifier.heightIn(min = 20.dp))
    }
}
