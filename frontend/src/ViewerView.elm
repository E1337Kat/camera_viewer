module ViewerView exposing (view)

{-| Draws the screen a logged-in user sees: a header with the controls, one
camera's live picture, and the other cameras to choose from. The state it
draws, and what each message does, is in `Viewer`.
-}

import Api exposing (Camera)
import ErrorText
import Html exposing (Html, button, div, h1, h2, header, main_, p, section, span, text)
import Html.Attributes exposing (class, type_)
import Html.Events exposing (onClick)
import Icon
import Player
import Theme exposing (Theme)
import Viewer exposing (Msg(..))


view : Theme -> Viewer.Model -> Html Msg
view theme viewer =
    main_ [ class "viewer-page" ]
        [ viewHeader theme viewer
        , ErrorText.view viewer.errorText
        , viewOneCamera viewer
        ]


viewHeader : Theme -> Viewer.Model -> Html Msg
viewHeader theme viewer =
    header [ class "viewer-header" ]
        [ div [ class "viewer-title" ]
            [ h1 [] [ text "Cameras" ]
            , p [ class "quiet" ] [ text (cameraCountText (List.length viewer.cameras)) ]
            ]
        , p [ class "quiet logged-in-as" ] [ text ("Logged in as " ++ viewer.username) ]
        , viewControls theme
        ]


cameraCountText : Int -> String
cameraCountText cameraCount =
    case cameraCount of
        0 ->
            "No cameras"

        1 ->
            "1 camera"

        _ ->
            String.fromInt cameraCount ++ " cameras"


{-| The buttons that are on every view of this screen. They are one element,
and the stylesheet decides where it goes: a bar fixed to the bottom of a
narrow screen, or the right-hand end of the header on a wide one.
-}
viewControls : Theme -> Html Msg
viewControls theme =
    div [ class "controls" ]
        [ Theme.viewButton ThemeButtonPressed theme
        , button [ type_ "button", class "logout-button", onClick LogoutClicked ]
            [ Icon.logOut
            , text "Log out"
            ]
        ]


{-| The "One camera" view: the chosen camera live, and the others below it or
beside it, waiting to be chosen.
-}
viewOneCamera : Viewer.Model -> Html Msg
viewOneCamera viewer =
    case liveCamera viewer of
        Just camera ->
            div [ class "one-camera" ]
                [ viewLiveCard camera viewer.playerStatus
                , viewOtherCameras (otherCameras viewer)
                ]

        Nothing ->
            p [] [ text "No camera is configured." ]


liveCamera : Viewer.Model -> Maybe Camera
liveCamera viewer =
    viewer.cameras
        |> List.filter (\camera -> Just camera.id == viewer.selectedCameraId)
        |> List.head


otherCameras : Viewer.Model -> List Camera
otherCameras viewer =
    List.filter (\camera -> Just camera.id /= viewer.selectedCameraId) viewer.cameras


viewLiveCard : Camera -> Player.Status -> Html Msg
viewLiveCard camera playerStatus =
    section [ class "card live-card" ]
        [ Player.view
            { cameraId = camera.id
            , status = playerStatus
            , onStatusChange = PlayerStatusChanged
            }
        , div [ class "live-caption" ]
            [ h2 [ class "camera-name" ] [ text camera.label ]
            , p [ class "quiet" ] [ text "Watching live" ]
            ]
        ]


{-| The cameras that are not live, each as a button that makes it the live
one. With a single camera there is nothing to list, and no heading either.
-}
viewOtherCameras : List Camera -> Html Msg
viewOtherCameras cameras =
    if List.isEmpty cameras then
        text ""

    else
        section [ class "other-cameras" ]
            (div [ class "other-cameras-heading" ]
                [ h2 [] [ text "Other cameras" ]
                , p [ class "quiet" ] [ text "Tap one to watch it live." ]
                ]
                :: List.map viewOtherCamera cameras
            )


{-| The tinted box is where the camera's last picture will go (step 6.5 of
`PLAN.md`). The parts are `span`s because a `button` may not contain a `div`.
-}
viewOtherCamera : Camera -> Html Msg
viewOtherCamera camera =
    button [ type_ "button", class "other-camera", onClick (CameraChosen camera.id) ]
        [ span [ class "still" ] []
        , span [ class "camera-name" ] [ text camera.label ]
        ]
