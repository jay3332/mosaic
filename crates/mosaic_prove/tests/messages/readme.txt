error[spec.refuted]: `Text` is cut: it is 278px wide and needs 294.5px when `self.width` is 320px and `label` is 294.5px wide
  --> app.mos:14:37
14 |     assert forall t in self.texts { t.width >= t.natural_width }
   |                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^ 
 --> app.mos:8:5
8 |     Text(label, fill: true, overflow: .ellipsis)
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this is 278px wide and 24px high, at 30px from the start and 0px from the top
  --> app.mos:14:37
14 |     assert forall t in self.texts { t.width >= t.natural_width }
   |                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^ `t.width` is 278px and `t.natural_width` is 294.5px
  note: in this example, `label` is "The meeting moves to Thursday because"
  fix (proved): let the `Row` scroll sideways
