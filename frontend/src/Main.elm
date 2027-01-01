module Main exposing (main)

{-| Decides which screen is shown: the login form or the viewer.

The page starts by asking the backend whether a session is already open, so
a reload keeps a logged-in user on the viewer. Each screen has its own
module (`Login`, `Viewer`) with its state, its messages and its view.

The theme (light or dark) is kept here, beside the screen, because it
outlives every screen: logging in or out does not change it.

-}

import Api exposing (Session)
import Browser
import Html exposing (Html, div, h1, header, main_, p, text)
import Html.Attributes exposing (class)
import Http
import Icon
import Login
import Theme exposing (Theme)
import Viewer
import ViewerView


{-| The flag is the theme the page starts in, worked out by `ts/main.ts`.
-}
main : Program String Model Msg
main =
    Browser.element
        { init = init
        , update = update
        , view = view
        , subscriptions = \_ -> Sub.none
        }


type alias Model =
    { theme : Theme
    , screen : Screen
    }


type Screen
    = Checking
    | LoggedOut Login.Model
    | LoggedIn Viewer.Model


init : String -> ( Model, Cmd Msg )
init themeFlag =
    ( { theme = Theme.fromFlag themeFlag, screen = Checking }
    , Api.getSession SessionAnswered
    )


type Msg
    = SessionAnswered (Result Http.Error Session)
    | ThemeButtonPressed
    | LoginMsg Login.Msg
    | ViewerMsg Viewer.Msg


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case ( msg, model.screen ) of
        ( ThemeButtonPressed, _ ) ->
            switchTheme model

        ( SessionAnswered (Ok session), _ ) ->
            ( { model | screen = LoggedIn (Viewer.init session) }, Cmd.none )

        ( SessionAnswered (Err error), _ ) ->
            ( { model | screen = LoggedOut (loginFormAfterSessionCheckFailed error) }
            , Cmd.none
            )

        ( LoginMsg loginMsg, LoggedOut loginForm ) ->
            if Login.wasAccepted loginMsg then
                -- Moving to `Checking` drops the form, and with it the password.
                ( { model | screen = Checking }, Api.getSession SessionAnswered )

            else
                let
                    ( changedLoginForm, loginCommand ) =
                        Login.update loginMsg loginForm
                in
                ( { model | screen = LoggedOut changedLoginForm }
                , Cmd.map LoginMsg loginCommand
                )

        ( ViewerMsg viewerMsg, LoggedIn viewer ) ->
            if Viewer.endsSession viewerMsg then
                ( { model | screen = LoggedOut Login.empty }, Cmd.none )

            else if Viewer.asksForOtherTheme viewerMsg then
                switchTheme model

            else
                let
                    ( changedViewer, viewerCommand ) =
                        Viewer.update viewerMsg viewer
                in
                ( { model | screen = LoggedIn changedViewer }
                , Cmd.map ViewerMsg viewerCommand
                )

        _ ->
            -- A message for a screen that is no longer shown.
            ( model, Cmd.none )


{-| Changes to the other theme. The front page and the viewer each draw a
theme button, and both end up here.
-}
switchTheme : Model -> ( Model, Cmd Msg )
switchTheme model =
    let
        chosenTheme =
            Theme.opposite model.theme
    in
    ( { model | theme = chosenTheme }, Theme.reportChoice chosenTheme )


{-| The login form to show when the session check fails. A 401 is the normal
answer for a visitor who is not logged in, so it needs no message.
-}
loginFormAfterSessionCheckFailed : Http.Error -> Login.Model
loginFormAfterSessionCheckFailed error =
    case error of
        Http.BadStatus 401 ->
            Login.empty

        _ ->
            Login.withError "Could not reach the server. Reload the page to try again."


view : Model -> Html Msg
view model =
    case model.screen of
        Checking ->
            -- Not "Log in to see the cameras.": the visitor may be logged in
            -- already, and the answer is on its way.
            viewFrontPage model.theme "Loading…" (text "")

        LoggedOut loginForm ->
            viewFrontPage model.theme
                "Log in to see the cameras."
                (Html.map LoginMsg (Login.view loginForm))

        LoggedIn viewer ->
            Html.map ViewerMsg (ViewerView.view model.theme viewer)


{-| The page a visitor sees before the viewer: the theme button, the app's
name with one line under it, and then the content (the login form, or nothing
while the page is still loading).
-}
viewFrontPage : Theme -> String -> Html Msg -> Html Msg
viewFrontPage theme lineUnderName content =
    main_ [ class "front-page" ]
        [ div [ class "top-row" ]
            [ Theme.viewButton ThemeButtonPressed theme ]
        , header [ class "app-name" ]
            [ div [ class "logo" ] [ Icon.camera ]
            , h1 [] [ text "Private Webcam" ]
            , p [ class "quiet" ] [ text lineUnderName ]
            ]
        , content
        ]
