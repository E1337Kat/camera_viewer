module Viewer exposing (Model, Msg, endsSession, init, update, view)

{-| The screen a logged-in user sees: one camera's live picture, how its
stream is doing, a button per camera, and logout.
-}

import Api exposing (Camera, Session)
import ErrorText
import Html exposing (Html, button, div, p, span, text)
import Html.Attributes exposing (attribute, class, classList, property, type_)
import Html.Events exposing (on, onClick)
import Html.Keyed
import Http
import Json.Decode as Decode exposing (Decoder)
import Json.Encode as Encode


type alias Model =
    { username : String
    , cameras : List Camera
    , selectedCameraId : Maybe String
    , playerStatus : PlayerStatus
    , errorText : Maybe String
    }


{-| How the selected camera's stream is doing, as `<cam-player>` reports it.
-}
type PlayerStatus
    = Connecting
    | Playing
    | Lost


{-| The viewer as it opens: showing the first camera in the configured list.
-}
init : Session -> Model
init session =
    { username = session.username
    , cameras = session.cameras
    , selectedCameraId = List.head session.cameras |> Maybe.map .id
    , playerStatus = Connecting
    , errorText = Nothing
    }


type Msg
    = CameraChosen String
    | PlayerStatusChanged PlayerStatus
    | SessionChecked (Result Http.Error Session)
    | LogoutClicked
    | LogoutAnswered (Result Http.Error ())


{-| Whether this message says the session is over. `Main` asks before calling
`update`, and shows the login screen when it is. A 401 counts wherever it
comes from: the session expired, or was ended somewhere else.
-}
endsSession : Msg -> Bool
endsSession msg =
    case msg of
        LogoutAnswered (Ok ()) ->
            True

        LogoutAnswered (Err (Http.BadStatus 401)) ->
            True

        SessionChecked (Err (Http.BadStatus 401)) ->
            True

        _ ->
            False


update : Msg -> Model -> ( Model, Cmd Msg )
update msg viewer =
    case msg of
        CameraChosen cameraId ->
            ( chooseCamera cameraId viewer, Cmd.none )

        PlayerStatusChanged Lost ->
            -- A stream also stops when its session ends, and the player
            -- cannot tell that from a network fault. Asking the backend
            -- can: its 401 sends the user to the login screen.
            ( { viewer | playerStatus = Lost }, Api.getSession SessionChecked )

        PlayerStatusChanged playerStatus ->
            ( { viewer | playerStatus = playerStatus }, Cmd.none )

        SessionChecked _ ->
            -- The session is still open, or the backend could not be
            -- reached. Either way the player keeps trying; see `endsSession`
            -- for the 401.
            ( viewer, Cmd.none )

        LogoutClicked ->
            ( { viewer | errorText = Nothing }, Api.postLogout LogoutAnswered )

        LogoutAnswered _ ->
            -- Only a failed logout gets here; see `endsSession`. The session
            -- is still open on the server, so the user must be told.
            ( { viewer | errorText = Just "Could not log out. Check the connection and try again." }
            , Cmd.none
            )


{-| Switches to another camera. Its player is a new element that starts by
connecting. Choosing the camera already shown changes nothing: its player
stays, so it will not report a new status.
-}
chooseCamera : String -> Model -> Model
chooseCamera cameraId viewer =
    if viewer.selectedCameraId == Just cameraId then
        viewer

    else
        { viewer | selectedCameraId = Just cameraId, playerStatus = Connecting }


view : Model -> Html Msg
view viewer =
    div [ class "viewer" ]
        [ viewPlayer viewer.selectedCameraId
        , viewPlayerStatus viewer.playerStatus
        , div [ class "cameras" ]
            (List.map (viewCameraButton viewer.selectedCameraId) viewer.cameras)
        , ErrorText.view viewer.errorText
        , p [ class "account" ]
            [ span [] [ text ("Logged in as " ++ viewer.username) ]
            , button [ type_ "button", onClick LogoutClicked ] [ text "Log out" ]
            ]
        ]


{-| The live picture. `<cam-player>` is defined in `ts/cam-player.ts`.

The element is keyed by the camera id, so choosing another camera replaces
it with a new one. Changing `src` on the old element would not work: the
player keeps the connection it already has. Removing the element is also
what stops the stream after logout.

`src` is set as a property, not as an attribute, because the player reads it
through a JavaScript setter. The backend only allows letters, digits, `_`
and `-` in a camera id, so the id needs no escaping here.

-}
viewPlayer : Maybe String -> Html Msg
viewPlayer selectedCameraId =
    case selectedCameraId of
        Just cameraId ->
            Html.Keyed.node "div"
                [ class "player" ]
                [ ( cameraId
                  , Html.node "cam-player"
                        [ property "src" (Encode.string ("/api/stream/" ++ cameraId))
                        , on "status" (Decode.map PlayerStatusChanged playerStatusDecoder)
                        ]
                        []
                  )
                ]

        Nothing ->
            p [] [ text "No camera is configured." ]


{-| Reads the `status` event of `<cam-player>`. The names are the `Status`
type in `ts/cam-player.ts`; an event with any other name is ignored.
-}
playerStatusDecoder : Decoder PlayerStatus
playerStatusDecoder =
    Decode.field "detail" Decode.string
        |> Decode.andThen playerStatusNamed


playerStatusNamed : String -> Decoder PlayerStatus
playerStatusNamed name =
    case name of
        "connecting" ->
            Decode.succeed Connecting

        "playing" ->
            Decode.succeed Playing

        "lost" ->
            Decode.succeed Lost

        _ ->
            Decode.fail ("unknown player status: " ++ name)


viewPlayerStatus : PlayerStatus -> Html msg
viewPlayerStatus playerStatus =
    -- `role="status"` makes a screen reader announce a change.
    p
        [ classList [ ( "status", True ), ( "lost", playerStatus == Lost ) ]
        , attribute "role" "status"
        ]
        [ text (playerStatusText playerStatus) ]


playerStatusText : PlayerStatus -> String
playerStatusText playerStatus =
    case playerStatus of
        Connecting ->
            "Connecting…"

        Playing ->
            "Live"

        Lost ->
            "Connection lost. Trying again…"


viewCameraButton : Maybe String -> Camera -> Html Msg
viewCameraButton selectedCameraId camera =
    button
        [ type_ "button"
        , onClick (CameraChosen camera.id)
        , attribute "aria-pressed" (trueOrFalse (selectedCameraId == Just camera.id))
        ]
        [ text camera.label ]


trueOrFalse : Bool -> String
trueOrFalse condition =
    if condition then
        "true"

    else
        "false"
