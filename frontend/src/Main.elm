module Main exposing (main)

{-| The whole UI: a login screen, and the viewer shown after login.

The page starts by asking the backend whether a session is already open, so
a reload keeps a logged-in user on the viewer.

-}

import Api exposing (Camera, Session)
import Browser
import Html exposing (Html, button, div, form, h1, input, label, li, main_, p, text, ul)
import Html.Attributes exposing (attribute, class, disabled, for, id, maxlength, required, spellcheck, type_, value)
import Html.Events exposing (onInput, onSubmit)
import Http


main : Program () Model Msg
main =
    Browser.element
        { init = init
        , update = update
        , view = view
        , subscriptions = \_ -> Sub.none
        }



-- MODEL


type Model
    = Checking
    | LoggedOut LoginForm
    | LoggedIn Viewer


type alias LoginForm =
    { username : String
    , password : String
    , code : String
    , errorText : Maybe String
    , isWaitingForAnswer : Bool
    }


type alias Viewer =
    { username : String
    , cameras : List Camera
    , selectedCameraId : Maybe String
    }


init : () -> ( Model, Cmd Msg )
init _ =
    ( Checking, Api.getSession SessionAnswered )


emptyLoginForm : LoginForm
emptyLoginForm =
    { username = ""
    , password = ""
    , code = ""
    , errorText = Nothing
    , isWaitingForAnswer = False
    }


{-| The viewer as it opens: showing the first camera in the configured list.
-}
viewerFor : Session -> Viewer
viewerFor session =
    { username = session.username
    , cameras = session.cameras
    , selectedCameraId = List.head session.cameras |> Maybe.map .id
    }



-- UPDATE


type Msg
    = SessionAnswered (Result Http.Error Session)
    | UsernameTyped String
    | PasswordTyped String
    | CodeTyped String
    | LoginSubmitted
    | LoginAnswered (Result Http.Error ())


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case ( msg, model ) of
        ( SessionAnswered (Ok session), _ ) ->
            ( LoggedIn (viewerFor session), Cmd.none )

        ( SessionAnswered (Err error), _ ) ->
            ( LoggedOut { emptyLoginForm | errorText = sessionErrorText error }, Cmd.none )

        ( UsernameTyped username, LoggedOut loginForm ) ->
            ( LoggedOut { loginForm | username = username }, Cmd.none )

        ( PasswordTyped password, LoggedOut loginForm ) ->
            ( LoggedOut { loginForm | password = password }, Cmd.none )

        ( CodeTyped typedText, LoggedOut loginForm ) ->
            ( LoggedOut { loginForm | code = sixDigitsFrom typedText }, Cmd.none )

        ( LoginSubmitted, LoggedOut loginForm ) ->
            submitLogin loginForm

        ( LoginAnswered (Ok ()), _ ) ->
            -- Moving to `Checking` drops the form, and with it the password.
            ( Checking, Api.getSession SessionAnswered )

        ( LoginAnswered (Err error), LoggedOut loginForm ) ->
            ( LoggedOut (loginFormAfterRefusal error loginForm), Cmd.none )

        _ ->
            -- A message for a screen that is no longer shown.
            ( model, Cmd.none )


{-| Sends the form, unless an earlier submit is still waiting for its answer.
-}
submitLogin : LoginForm -> ( Model, Cmd Msg )
submitLogin loginForm =
    if loginForm.isWaitingForAnswer then
        ( LoggedOut loginForm, Cmd.none )

    else
        ( LoggedOut { loginForm | errorText = Nothing, isWaitingForAnswer = True }
        , Api.postLogin
            { username = loginForm.username
            , password = loginForm.password
            , code = loginForm.code
            }
            LoginAnswered
        )


{-| The form after a failed login. The username stays. The password and the
code are cleared: the user cannot see which one was mistyped, and the code
will soon have expired anyway.
-}
loginFormAfterRefusal : Http.Error -> LoginForm -> LoginForm
loginFormAfterRefusal error loginForm =
    { loginForm
        | password = ""
        , code = ""
        , errorText = Just (loginErrorText error)
        , isWaitingForAnswer = False
    }


{-| Keeps what a one-time code can contain. An authenticator app may show the
code as "123 456", and pasting that should work.
-}
sixDigitsFrom : String -> String
sixDigitsFrom typedText =
    typedText
        |> String.filter Char.isDigit
        |> String.left 6


{-| What to tell the user when the session check fails. A 401 is the normal
answer for a visitor who is not logged in, so it needs no message.
-}
sessionErrorText : Http.Error -> Maybe String
sessionErrorText error =
    case error of
        Http.BadStatus 401 ->
            Nothing

        _ ->
            Just "Could not reach the server. Reload the page to try again."


{-| What to tell the user when a login fails. The backend answers a wrong
password and a wrong code with the same 401, so this message cannot say
which part was wrong, and must not guess.
-}
loginErrorText : Http.Error -> String
loginErrorText error =
    case error of
        Http.BadStatus 401 ->
            "Wrong username, password or code."

        Http.BadStatus 429 ->
            "Too many failed attempts. Wait a few minutes, then try again."

        _ ->
            "Could not log in: the server did not answer as expected. Try again."



-- VIEW


view : Model -> Html Msg
view model =
    main_ []
        [ h1 [] [ text "Private Webcam" ]
        , case model of
            Checking ->
                p [] [ text "Loading…" ]

            LoggedOut loginForm ->
                viewLoginForm loginForm

            LoggedIn viewer ->
                viewPlaceholderViewer viewer
        ]


viewLoginForm : LoginForm -> Html Msg
viewLoginForm loginForm =
    form [ class "login", onSubmit LoginSubmitted ]
        [ viewErrorText loginForm.errorText
        , label [ for "username" ] [ text "Username" ]
        , input
            [ id "username"
            , type_ "text"
            , value loginForm.username
            , onInput UsernameTyped
            , required True
            , spellcheck False
            , attribute "autocomplete" "username"
            , attribute "autocapitalize" "none"
            ]
            []
        , label [ for "password" ] [ text "Password" ]
        , input
            [ id "password"
            , type_ "password"
            , value loginForm.password
            , onInput PasswordTyped
            , required True
            , attribute "autocomplete" "current-password"
            ]
            []
        , label [ for "code" ] [ text "Code from your authenticator app" ]
        , input
            [ id "code"
            , type_ "text"
            , value loginForm.code
            , onInput CodeTyped
            , required True
            , maxlength 6
            , attribute "inputmode" "numeric"
            , attribute "autocomplete" "one-time-code"
            ]
            []
        , button [ type_ "submit", disabled loginForm.isWaitingForAnswer ]
            [ text "Log in" ]
        ]


viewErrorText : Maybe String -> Html msg
viewErrorText errorText =
    case errorText of
        Just message ->
            -- `role="alert"` makes a screen reader announce the message.
            p [ class "error", attribute "role" "alert" ] [ text message ]

        Nothing ->
            text ""


{-| Stands in for the viewer until plan step 4.2 adds the player.
-}
viewPlaceholderViewer : Viewer -> Html msg
viewPlaceholderViewer viewer =
    div [ class "viewer" ]
        [ p [] [ text ("Logged in as " ++ viewer.username ++ ".") ]
        , ul [] (List.map (viewCameraName viewer.selectedCameraId) viewer.cameras)
        ]


viewCameraName : Maybe String -> Camera -> Html msg
viewCameraName selectedCameraId camera =
    if selectedCameraId == Just camera.id then
        li [] [ text (camera.label ++ " (selected)") ]

    else
        li [] [ text camera.label ]
