module Login exposing (Model, Msg, empty, update, view, wasAccepted, withError)

{-| The login screen: username, password and one-time code, sent together.
-}

import Api
import ErrorText
import Html exposing (Html, button, form, input, label, text)
import Html.Attributes exposing (attribute, class, disabled, for, id, maxlength, required, spellcheck, type_, value)
import Html.Events exposing (onInput, onSubmit)
import Http


type alias Model =
    { username : String
    , password : String
    , code : String
    , errorText : Maybe String
    , isWaitingForAnswer : Bool
    }


empty : Model
empty =
    { username = ""
    , password = ""
    , code = ""
    , errorText = Nothing
    , isWaitingForAnswer = False
    }


{-| An empty form that opens with a message above it.
-}
withError : String -> Model
withError message =
    { empty | errorText = Just message }


type Msg
    = UsernameTyped String
    | PasswordTyped String
    | CodeTyped String
    | Submitted
    | Answered (Result Http.Error ())


{-| Whether this message says the backend accepted the login. `Main` asks
before calling `update`, and leaves this screen when it did.
-}
wasAccepted : Msg -> Bool
wasAccepted msg =
    case msg of
        Answered (Ok ()) ->
            True

        _ ->
            False


update : Msg -> Model -> ( Model, Cmd Msg )
update msg loginForm =
    case msg of
        UsernameTyped username ->
            ( { loginForm | username = username }, Cmd.none )

        PasswordTyped password ->
            ( { loginForm | password = password }, Cmd.none )

        CodeTyped typedText ->
            ( { loginForm | code = sixDigitsFrom typedText }, Cmd.none )

        Submitted ->
            submit loginForm

        Answered (Ok ()) ->
            -- `Main` has already left this screen; see `wasAccepted`.
            ( loginForm, Cmd.none )

        Answered (Err error) ->
            ( afterRefusal error loginForm, Cmd.none )


{-| Sends the form, unless an earlier submit is still waiting for its answer.
-}
submit : Model -> ( Model, Cmd Msg )
submit loginForm =
    if loginForm.isWaitingForAnswer then
        ( loginForm, Cmd.none )

    else
        ( { loginForm | errorText = Nothing, isWaitingForAnswer = True }
        , Api.postLogin
            { username = loginForm.username
            , password = loginForm.password
            , code = loginForm.code
            }
            Answered
        )


{-| The form after a failed login. The username stays. The password and the
code are cleared: the user cannot see which one was mistyped, and the code
will soon have expired anyway.
-}
afterRefusal : Http.Error -> Model -> Model
afterRefusal error loginForm =
    { loginForm
        | password = ""
        , code = ""
        , errorText = Just (refusalText error)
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


{-| What to tell the user when a login fails. The backend answers a wrong
password and a wrong code with the same 401, so this message cannot say
which part was wrong, and must not guess.
-}
refusalText : Http.Error -> String
refusalText error =
    case error of
        Http.BadStatus 401 ->
            "Wrong username, password or code."

        Http.BadStatus 429 ->
            "Too many failed attempts. Wait a few minutes, then try again."

        _ ->
            "Could not log in: the server did not answer as expected. Try again."


view : Model -> Html Msg
view loginForm =
    form [ class "login", onSubmit Submitted ]
        [ ErrorText.view loginForm.errorText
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
