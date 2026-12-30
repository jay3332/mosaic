// Shows `Review` of `docs/guide/into-android.md` once with Compose and once with views.
package com.example.shop

import android.app.Activity
import android.os.Bundle
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import mosaic.books.ReviewView

class ComposeActivity : ComponentActivity() {
  override fun onCreate(state: Bundle?) {
    super.onCreate(state)
    setContent {
      var stars by remember { mutableStateOf(2) }
      Column(Modifier.padding(top = 100.dp)) {
        BasicText("$stars stars")
        Review(title = "Emma", stars = stars, onRate = { stars = it })
      }
    }
  }
}

class ViewsActivity : Activity() {
  override fun onCreate(state: Bundle?) {
    super.onCreate(state)
    setContentView(R.layout.views)
    val told = findViewById<TextView>(R.id.told)
    val review = findViewById<ReviewView>(R.id.review)
    fun show(stars: Int) {
      told.text = "$stars stars"
      review.title("Emma").stars(stars)
    }
    review.onRate { show(it) }
    show(2)
  }

  override fun onDestroy() {
    findViewById<ReviewView>(R.id.review).close()
    super.onDestroy()
  }
}
