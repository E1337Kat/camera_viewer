module Viewer exposing (Model, Msg, endsSession, init, update, view)

{-| The screen a logged-in user sees: one camera's live picture, a button
per camera, and logout.
-}

import Api exposing (Camera, Session)
import ErrorText
import Html exposing (Html, button, div, p, span, text)
import Html.Attributes exposing (attribute, class, property, type_)
import Html.Events exposing (onClick)
import Html.Keyed
import Http
import Json.Encode as Encode


type alias Model =
    { username : String
    , cameras : List Camera
    , selectedCameraId : Maybe String
    , errorText : Maybe String
    }


{-| The viewer as it opens: showing the first camera in the configured list.
-}
init : Session -> Model
init session =
    { username = session.username
    , cameras = session.cameras
    , selectedCameraId = List.head session.cameras |> Maybe.map .id
    , errorText = Nothing
    }


type Msg
    = CameraChosen String
    | LogoutClicked
    | LogoutAnswered (Result Http.Error ())


{-| Whether this message says the session is over. `Main` asks before calling
`update`, and shows the login screen when it is. A 401 counts: the session
had already ended before the logout request arrived.
-}
endsSession : Msg -> Bool
endsSession msg =
    case msg of
        LogoutAnswered (Ok ()) ->
            True

        LogoutAnswered (Err (Http.BadStatus 401)) ->
            True

        _ ->
            False


update : Msg -> Model -> ( Model, Cmd Msg )
update msg viewer =
    case msg of
        CameraChosen cameraId ->
            ( { viewer | selectedCameraId = Just cameraId }, Cmd.none )

        LogoutClicked ->
            ( { viewer | errorText = Nothing }, Api.postLogout LogoutAnswered )

        LogoutAnswered _ ->
            -- Only a failed logout gets here; see `endsSession`. The session
            -- is still open on the server, so the user must be told.
            ( { viewer | errorText = Just "Could not log out. Check the connection and try again." }
            , Cmd.none
            )


view : Model -> Html Msg
view viewer =
    div [ class "viewer" ]
        [ viewPlayer viewer.selectedCameraId
        , div [ class "cameras" ]
            (List.map (viewCameraButton viewer.selectedCameraId) viewer.cameras)
        , ErrorText.view viewer.errorText
        , p [ class "account" ]
            [ span [] [ text ("Logged in as " ++ viewer.username) ]
            , button [ type_ "button", onClick LogoutClicked ] [ text "Log out" ]
            ]
        ]


{-| The live picture. `<cam-player>` is defined in `static/cam-player.js`.

The element is keyed by the camera id, so choosing another camera replaces
it with a new one. Changing `src` on the old element would not work: the
player keeps the connection it already has. Removing the element is also
what stops the stream after logout.

`src` is set as a property, not as an attribute, because the player reads it
through a JavaScript setter. The backend only allows letters, digits, `_`
and `-` in a camera id, so the id needs no escaping here.

-}
viewPlayer : Maybe String -> Html msg
viewPlayer selectedCameraId =
    case selectedCameraId of
        Just cameraId ->
            Html.Keyed.node "div"
                [ class "player" ]
                [ ( cameraId
                  , Html.node "cam-player"
                        [ property "src" (Encode.string ("/api/stream/" ++ cameraId)) ]
                        []
                  )
                ]

        Nothing ->
            p [] [ text "No camera is configured." ]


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
