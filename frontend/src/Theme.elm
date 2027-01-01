port module Theme exposing (Theme, fromFlag, opposite, reportChoice, viewButton)

{-| The light and the dark theme, and the button that switches between them.

The colours of each theme are in `static/style.css`. Which of the two the page
uses is decided by an attribute on the page's `<html>` element, which is
outside the part of the page that Elm draws. So `ts/main.ts` sets that
attribute: it picks the theme the page starts in and hands it to Elm as a
flag, and Elm tells it through a port when the user picks the other one.

-}

import Html exposing (Html, button, text)
import Html.Attributes exposing (attribute, class, type_)
import Html.Events exposing (onClick)
import Icon
import Svg exposing (Svg)


type Theme
    = Light
    | Dark


{-| The theme `main.ts` started the page in. It sends the word `light` or
the word `dark`.
-}
fromFlag : String -> Theme
fromFlag flag =
    if flag == "dark" then
        Dark

    else
        Light


opposite : Theme -> Theme
opposite theme =
    case theme of
        Light ->
            Dark

        Dark ->
            Light


{-| Tells `main.ts` which theme the user chose. It repaints the page in that
theme and remembers the choice on this device.
-}
reportChoice : Theme -> Cmd msg
reportChoice theme =
    themeChosen (wordForMainTs theme)


port themeChosen : String -> Cmd msg


wordForMainTs : Theme -> String
wordForMainTs theme =
    case theme of
        Light ->
            "light"

        Dark ->
            "dark"


{-| The button shows the theme that is on. Pressing it switches to the other.
-}
viewButton : msg -> Theme -> Html msg
viewButton whenPressed theme =
    button
        [ type_ "button"
        , class "theme-button"
        , onClick whenPressed

        -- The name alone ("Light") would not tell a screen reader's user
        -- what pressing the button does.
        , attribute "aria-label" (spokenLabel theme)
        ]
        [ icon theme
        , text (name theme)
        ]


name : Theme -> String
name theme =
    case theme of
        Light ->
            "Light"

        Dark ->
            "Dark"


spokenLabel : Theme -> String
spokenLabel theme =
    case theme of
        Light ->
            "Light theme is on. Switch to dark theme."

        Dark ->
            "Dark theme is on. Switch to light theme."


icon : Theme -> Svg msg
icon theme =
    case theme of
        Light ->
            Icon.sun

        Dark ->
            Icon.moon
