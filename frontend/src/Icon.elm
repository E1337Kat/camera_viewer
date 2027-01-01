module Icon exposing (camera, logOut, moon, sun)

{-| The icons, as small line drawings.

Each one is an inline SVG, so it takes the colour of the text around it and
needs no image file. The stylesheet sets the size (the `icon` class).

-}

import Html.Attributes exposing (attribute)
import Svg exposing (Svg, circle, path, rect, svg)
import Svg.Attributes exposing (class, cx, cy, d, fill, height, r, rx, stroke, strokeLinecap, strokeLinejoin, strokeWidth, viewBox, width, x, y)


{-| The camera on the login screen: a body with a lens hood to its right.
-}
camera : Svg msg
camera =
    lineDrawing
        [ rect [ x "3", y "7", width "12", height "10", rx "2" ] []
        , path [ d "M15 11l6-3v8l-6-3" ] []
        ]


{-| Stands for the light theme: a disc with eight rays.
-}
sun : Svg msg
sun =
    lineDrawing
        [ circle [ cx "12", cy "12", r "4" ] []
        , path [ d "M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" ] []
        ]


{-| Stands for the dark theme: a crescent.
-}
moon : Svg msg
moon =
    lineDrawing
        [ path [ d "M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z" ] []
        ]


{-| For the "Log out" button: an arrow leaving through an open door.
-}
logOut : Svg msg
logOut =
    lineDrawing
        [ path [ d "M10 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h4M15 8l4 4-4 4M19 12H9" ] []
        ]


{-| Shapes drawn on a 24 by 24 grid with a rounded line, two units thick, in
the colour of the surrounding text.

Screen readers skip every icon (`aria-hidden`): an icon here always sits
beside words that say the same thing, or inside a button that has a label.

-}
lineDrawing : List (Svg msg) -> Svg msg
lineDrawing shapes =
    svg
        [ class "icon"
        , viewBox "0 0 24 24"
        , fill "none"
        , stroke "currentColor"
        , strokeWidth "2"
        , strokeLinecap "round"
        , strokeLinejoin "round"
        , attribute "aria-hidden" "true"
        ]
        shapes
