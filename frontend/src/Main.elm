module Main exposing (main)

{-| Decides which screen is shown: the login form or the viewer.

The page starts by asking the backend whether a session is already open, so
a reload keeps a logged-in user on the viewer. Each screen has its own
module (`Login`, `Viewer`) with its state, its messages and its view.

-}

import Api exposing (Session)
import Browser
import Html exposing (Html, h1, main_, p, text)
import Http
import Login
import Viewer


main : Program () Model Msg
main =
    Browser.element
        { init = init
        , update = update
        , view = view
        , subscriptions = \_ -> Sub.none
        }


type Model
    = Checking
    | LoggedOut Login.Model
    | LoggedIn Viewer.Model


init : () -> ( Model, Cmd Msg )
init _ =
    ( Checking, Api.getSession SessionAnswered )


type Msg
    = SessionAnswered (Result Http.Error Session)
    | LoginMsg Login.Msg
    | ViewerMsg Viewer.Msg


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case ( msg, model ) of
        ( SessionAnswered (Ok session), _ ) ->
            ( LoggedIn (Viewer.init session), Cmd.none )

        ( SessionAnswered (Err error), _ ) ->
            ( LoggedOut (loginFormAfterSessionCheckFailed error), Cmd.none )

        ( LoginMsg loginMsg, LoggedOut loginForm ) ->
            if Login.wasAccepted loginMsg then
                -- Moving to `Checking` drops the form, and with it the password.
                ( Checking, Api.getSession SessionAnswered )

            else
                Login.update loginMsg loginForm
                    |> Tuple.mapBoth LoggedOut (Cmd.map LoginMsg)

        ( ViewerMsg viewerMsg, LoggedIn viewer ) ->
            if Viewer.endsSession viewerMsg then
                ( LoggedOut Login.empty, Cmd.none )

            else
                Viewer.update viewerMsg viewer
                    |> Tuple.mapBoth LoggedIn (Cmd.map ViewerMsg)

        _ ->
            -- A message for a screen that is no longer shown.
            ( model, Cmd.none )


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
    main_ []
        [ h1 [] [ text "Private Webcam" ]
        , case model of
            Checking ->
                p [] [ text "Loading…" ]

            LoggedOut loginForm ->
                Html.map LoginMsg (Login.view loginForm)

            LoggedIn viewer ->
                Html.map ViewerMsg (Viewer.view viewer)
        ]
