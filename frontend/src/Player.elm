module Player exposing (Status(..), view)

{-| One camera's live picture, with a label over it that says how its stream
is doing.

The picture itself is the `<cam-player>` element, defined in
`ts/cam-player.ts`. It reports how the stream is doing in a `status` event.

-}

import Html exposing (Html, div, p, span, text)
import Html.Attributes exposing (attribute, class, property)
import Html.Events exposing (on)
import Html.Keyed
import Json.Decode as Decode exposing (Decoder)
import Json.Encode as Encode


{-| How a camera's stream is doing, as `<cam-player>` reports it.
-}
type Status
    = Connecting
    | Playing
    | Lost


{-| The live picture of the camera with this id.

The player is keyed by the camera id, so asking for another camera replaces
it with a new element. Changing `src` on the old element would not work: the
player keeps the connection it already has. Removing the element is also
what stops the stream after logout.

`src` is set as a property, not as an attribute, because the player reads it
through a JavaScript setter. The backend only allows letters, digits, `_`
and `-` in a camera id, so the id needs no escaping here.

-}
view : { cameraId : String, status : Status, onStatusChange : Status -> msg } -> Html msg
view { cameraId, status, onStatusChange } =
    div [ class "picture" ]
        [ Html.Keyed.node "div"
            [ class "player" ]
            [ ( cameraId
              , Html.node "cam-player"
                    [ property "src" (Encode.string ("/api/stream/" ++ cameraId))
                    , on "status" (Decode.map onStatusChange statusDecoder)
                    ]
                    []
              )
            ]
        , viewStatusLabel status
        ]


{-| Reads the `status` event of `<cam-player>`. The names are the `Status`
type in `ts/cam-player.ts`; an event with any other name is ignored.
-}
statusDecoder : Decoder Status
statusDecoder =
    Decode.field "detail" Decode.string
        |> Decode.andThen statusNamed


statusNamed : String -> Decoder Status
statusNamed name =
    case name of
        "connecting" ->
            Decode.succeed Connecting

        "playing" ->
            Decode.succeed Playing

        "lost" ->
            Decode.succeed Lost

        _ ->
            Decode.fail ("unknown player status: " ++ name)


viewStatusLabel : Status -> Html msg
viewStatusLabel status =
    -- `role="status"` makes a screen reader announce a change.
    p [ class "status-label", attribute "role" "status" ]
        [ viewLiveDot status
        , text (statusText status)
        ]


{-| The green dot that goes with the word "Live", and with nothing else.
-}
viewLiveDot : Status -> Html msg
viewLiveDot status =
    case status of
        Playing ->
            span [ class "live-dot" ] []

        _ ->
            text ""


statusText : Status -> String
statusText status =
    case status of
        Connecting ->
            "Connecting…"

        Playing ->
            "Live"

        Lost ->
            "Connection lost. Trying again…"
