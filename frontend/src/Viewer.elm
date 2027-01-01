module Viewer exposing (Model, Msg(..), asksForOtherTheme, endsSession, init, update)

{-| What the viewer screen remembers and how it reacts: which camera is
live, how its stream is doing, and logging out. `ViewerView` draws it.
-}

import Api exposing (Camera, Session)
import Http
import Player


type alias Model =
    { username : String
    , cameras : List Camera
    , selectedCameraId : Maybe String
    , playerStatus : Player.Status
    , errorText : Maybe String
    }


{-| The viewer as it opens: showing the first camera in the configured list.
-}
init : Session -> Model
init session =
    { username = session.username
    , cameras = session.cameras
    , selectedCameraId = List.head session.cameras |> Maybe.map .id
    , playerStatus = Player.Connecting
    , errorText = Nothing
    }


type Msg
    = CameraChosen String
    | PlayerStatusChanged Player.Status
    | SessionChecked (Result Http.Error Session)
    | ThemeButtonPressed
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


{-| Whether this message is a press on the theme button. The button is drawn
on this screen, but the theme belongs to `Main`, which asks before calling
`update` and switches the theme itself.
-}
asksForOtherTheme : Msg -> Bool
asksForOtherTheme msg =
    case msg of
        ThemeButtonPressed ->
            True

        _ ->
            False


update : Msg -> Model -> ( Model, Cmd Msg )
update msg viewer =
    case msg of
        CameraChosen cameraId ->
            ( chooseCamera cameraId viewer, Cmd.none )

        PlayerStatusChanged Player.Lost ->
            -- A stream also stops when its session ends, and the player
            -- cannot tell that from a network fault. Asking the backend
            -- can: its 401 sends the user to the login screen.
            ( { viewer | playerStatus = Player.Lost }, Api.getSession SessionChecked )

        PlayerStatusChanged playerStatus ->
            ( { viewer | playerStatus = playerStatus }, Cmd.none )

        SessionChecked _ ->
            -- The session is still open, or the backend could not be
            -- reached. Either way the player keeps trying; see `endsSession`
            -- for the 401.
            ( viewer, Cmd.none )

        ThemeButtonPressed ->
            -- `Main` has already switched the theme; see `asksForOtherTheme`.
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
        { viewer | selectedCameraId = Just cameraId, playerStatus = Player.Connecting }
