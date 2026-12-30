#import "../lib/spec.typ": *
#import "../generated/properties.typ": argument-types, events, properties, space-types, things

= Properties <appendix-properties>

These tables are made from the sources of the standard library by `spec/properties.py`.

== Properties of the built-in views <appendix-properties-views>

Every universal argument and every property of a built-in view, in alphabetical order.
"Every view" means that the property is a universal argument (#sec("views-arguments")).
"Affects" says what a change can alter: _layout_ is boxes and what is painted, _paint_ only what is painted, and _meaning_ neither, except that `hover_only` and `modal` decide whether a layer and its scrim are shown.
A property that _moves_ changes gradually when `animate` is set (#sec("views-motion")), with the motion of the part in parentheses (#sec("views-motion-parts")), and one that is _inherited_ passes to what is inside (#sec("style-precedence")).

A default in slanted type isn't a value that a program could write. _unset_ means that the property has no effect. A default in `code` that is the name of a property means "whatever that property is".

#properties

`children: View` of `Row`, `Column`, `Box`, `Grid`, `Flow`, `Scroll`, `Text` and `Layer` isn't in the table.

== Arguments of things in space <appendix-properties-things>

What `Scene3D` has besides the universal arguments, and all that things accept (#sec("space-kinds")). A thing has no events. All of these change at once, also when `animate` is set.

#things

`children: ScenePart` of `Scene3D`, `Group` and `Mesh` isn't in the table.

== Built-in events <appendix-properties-events>

#Sec("input-events") says when each is sent and to which view.

#events

== Types of arguments <appendix-properties-types>

The types that the tables above name, without their functions and constants. An enum's constants, such as `Extent.fill`, are described where the type is used.

#argument-types

Those of the table about things in space:

#space-types
