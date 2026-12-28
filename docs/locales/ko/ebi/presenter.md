# Presenter

Ebi 웹 미리보기는 재생 시간이 유한하고 `page()`로 정지 지점을 지정한 애니메이션을 자동으로 프레젠테이션으로 엽니다. 화살표로 페이지를 이동하고 네 모서리 아이콘으로 전체 화면을 전환하세요.

* 열면 재생이 시작되고 첫 번째 `page()` 정지 지점에서 일시 중지됩니다.
* <kbd>Right</kbd>, <kbd>Page Down</kbd> 또는 <kbd>Space</kbd> 키를 누르면 다음 정지 지점으로 이동합니다.
* <kbd>Left</kbd> 또는 <kbd>Page Up</kbd> 키를 누르면 이전 정지 지점으로 돌아갑니다(전환 중에는
  마지막으로 도달했던 정지 지점으로 돌아갑니다).
* <kbd>F11</kbd> 키로 전체 화면을 전환하고, <kbd>Escape</kbd> 키로 전체 화면을 종료합니다.

재생을 일시 중지할 외부 애니메이션 시퀀스의 위치에 `page()`를 배치하세요.
프레젠터는 마지막 `page()` 이후 모든 애니메이션이 끝나는 지점에서도
정지합니다. 일반 Ebi 렌더링은 `page()`의 길이를 0으로 처리합니다. 시간 기반
정지가 필요하면 `wait(duration)`을 사용하세요. 레이어는 페이지가 바뀌어도
유지되므로, 다음으로 넘어갈 때 이전 요소를 숨기거나 애니메이션으로 내보내세요.

```ebi-scene
scenes/presenter.ebi
```

CLI에서 `ebi render deck.ebi --page 1 --output slide.png`로 단일 스톱을 렌더링하거나 `ebi pages deck.ebi --output slides/`로 모든 페이지를 한 번에 내보낼 수 있습니다.
