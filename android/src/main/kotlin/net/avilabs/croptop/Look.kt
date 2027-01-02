package net.avilabs.croptop

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.graphics.Color

/** The icon's, below white words in the light and in the dark. */
val Pink = Color(0xFFCF0063)

private val INK = Color(0xFF17181C)

/** For marks and words in the dark. */
private val PALE_PINK = Color(0xFFFF74B0)
private val PALEST_PINK = Color(0xFFFFD9E3)
private val DARK_PINK = Color(0xFF4A0024)

private val LIGHT = lightColorScheme(
    primary = Pink, onPrimary = Color.White, primaryContainer = PALEST_PINK, onPrimaryContainer = DARK_PINK, inversePrimary = PALE_PINK,
    secondary = Color(0xFF5A5C64), onSecondary = Color.White, secondaryContainer = PALEST_PINK, onSecondaryContainer = Color(0xFF8E0044),
    background = Color.White, onBackground = INK, surface = Color.White, onSurface = INK, surfaceTint = Color.White,
    surfaceVariant = Color(0xFFE6E7EA), onSurfaceVariant = Color(0xFF4C4E56), outline = Color(0xFF777982), outlineVariant = Color(0xFFD0D1D6),
    surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFF8F8FA), surfaceContainer = Color(0xFFF3F3F5),
    surfaceContainerHigh = Color(0xFFECEDEF), surfaceContainerHighest = Color(0xFFE6E7EA), inverseSurface = INK, inverseOnSurface = Color.White,
)

private val DARK = darkColorScheme(
    primary = PALE_PINK, onPrimary = DARK_PINK, primaryContainer = Color(0xFF6E0036), onPrimaryContainer = PALEST_PINK, inversePrimary = Pink,
    secondary = Color(0xFFC3C4CB), onSecondary = INK, secondaryContainer = Color(0xFF5C0A33), onSecondaryContainer = PALEST_PINK,
    background = INK, onBackground = Color(0xFFF1F1F3), surface = INK, onSurface = Color(0xFFF1F1F3), surfaceTint = INK,
    surfaceVariant = Color(0xFF2E2F36), onSurfaceVariant = Color(0xFFC3C4CB), outline = Color(0xFF8E9099), outlineVariant = Color(0xFF43454D),
    surfaceContainerLowest = Color(0xFF101114), surfaceContainerLow = Color(0xFF1C1D22), surfaceContainer = Color(0xFF212228),
    surfaceContainerHigh = Color(0xFF282930), surfaceContainerHighest = Color(0xFF2E2F36), inverseSurface = Color(0xFFF1F1F3), inverseOnSurface = INK,
)

@Composable
fun Look(content: @Composable () -> Unit) = MaterialTheme(if (isSystemInDarkTheme()) DARK else LIGHT, content = content)

/** Around a picture is grey, or its own colours would look different from what they are. */
val stageColor @Composable @ReadOnlyComposable get() = if (isSystemInDarkTheme()) Color(0xFF101114) else Color(0xFFE6E7EA)

/** What people should know before they go on. */
val warningColor @Composable @ReadOnlyComposable get() = if (isSystemInDarkTheme()) Color(0xFFFFB574) else Color(0xFF8F4300)
