# SwiftUI

The three programs of [`../appkit`](../appkit) with SwiftUI. They are built, checked and measured together, and its README says how, and what the numbers mean:

```sh
node ../appkit/shared/check.mjs swiftui
node ../appkit/shared/measure.mjs
```

The rows are a `LazyVStack` in a `ScrollView`. A `List` is the other usual way. It was tried with the same rows: scrolling took about as long, but typing took far longer whenever the filter let many rows in again, because a `List` works out which of 10,000 rows came and went, and it wrote warnings about its own table to the log. The rows need nothing that only a `List` has, so the faster way is here.
