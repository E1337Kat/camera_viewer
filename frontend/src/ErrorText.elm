module ErrorText exposing (view)

{-| How every screen shows a problem to the user.
-}

import Html exposing (Html, p, text)
import Html.Attributes exposing (attribute, class)


view : Maybe String -> Html msg
view errorText =
    case errorText of
        Just message ->
            -- `role="alert"` makes a screen reader announce the message.
            p [ class "error", attribute "role" "alert" ] [ text message ]

        Nothing ->
            text ""
