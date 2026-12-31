module Api exposing (Camera, Session, getSession, postLogin, postLogout)

{-| The requests the UI sends to the backend, and the shape of the answers.

Every URL is a path on the page's own origin, so the browser sends the
session cookie with each request and adds the `Origin` header the backend
requires on a POST. Elm never sees the cookie: it is `HttpOnly`.

-}

import Http
import Json.Decode as Decode exposing (Decoder)
import Json.Encode as Encode


{-| The answer of `GET /api/session`: who is logged in and what they may watch.
-}
type alias Session =
    { username : String
    , cameras : List Camera
    }


type alias Camera =
    { id : String
    , label : String
    }


{-| Asks who is logged in. The backend answers 401 when nobody is.
-}
getSession : (Result Http.Error Session -> msg) -> Cmd msg
getSession toMsg =
    Http.get
        { url = "/api/session"
        , expect = Http.expectJson toMsg sessionDecoder
        }


{-| Sends both login factors in one request. The backend answers 204 and sets
the session cookie, or 401 whichever part was wrong, or 429 after too many
failed attempts.
-}
postLogin :
    { username : String, password : String, code : String }
    -> (Result Http.Error () -> msg)
    -> Cmd msg
postLogin loginDetails toMsg =
    Http.post
        { url = "/api/login"
        , body = Http.jsonBody (encodeLoginDetails loginDetails)
        , expect = Http.expectWhatever toMsg
        }


{-| Ends the session. The backend answers 204 and also closes the session's
open video streams.
-}
postLogout : (Result Http.Error () -> msg) -> Cmd msg
postLogout toMsg =
    Http.post
        { url = "/api/logout"
        , body = Http.emptyBody
        , expect = Http.expectWhatever toMsg
        }


encodeLoginDetails :{ username : String, password : String, code : String } -> Encode.Value
encodeLoginDetails loginDetails =
    Encode.object
        [ ( "username", Encode.string loginDetails.username )
        , ( "password", Encode.string loginDetails.password )
        , ( "code", Encode.string loginDetails.code )
        ]


sessionDecoder : Decoder Session
sessionDecoder =
    Decode.map2 Session
        (Decode.field "username" Decode.string)
        (Decode.field "cameras" (Decode.list cameraDecoder))


cameraDecoder : Decoder Camera
cameraDecoder =
    Decode.map2 Camera
        (Decode.field "id" Decode.string)
        (Decode.field "label" Decode.string)
