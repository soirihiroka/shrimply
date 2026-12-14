# 립싱크

`mouth()`는 [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes)의
모양을 사용하여 캐릭터의 입을 음성에 맞춥니다.

## 표현식에서 입 모양 사용하기

`mouth()`는 현재 시간의 마스터 믹스를 사용합니다. `mouth([1])`은 오디오
트랙 1을 사용합니다. `mouth([0, 2])`는 해당 트랙들을 사용합니다.

결과는 다음 모양 중 하나입니다:

| 모양 | 예시 | 용도 |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="입술을 다문 Rhubarb 입 모양 A" width="140"> | M, B, P 발음을 위한 다문 입입니다. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="이를 악문 Rhubarb 입 모양 B" width="140"> | 이를 악물고 살짝 벌린 입으로, 대부분의 자음과 “ee” 같은 발음에 사용합니다. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="적당히 벌린 Rhubarb 입 모양 C" width="140"> | “eh” 및 “ae” 같은 모음을 위한 벌린 입입니다. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="크게 벌린 Rhubarb 입 모양 D" width="140"> | “aa” 같은 모음을 위한 크게 벌린 입입니다. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="약간 둥근 Rhubarb 입 모양 E" width="140"> | “off” 및 “bird” 같은 발음을 위한 약간 둥근 입입니다. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="입술을 오므린 Rhubarb 입 모양 F" width="140"> | “you”, “show”, “way” 같은 발음을 위한 오므린 입술입니다. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="윗니가 아랫입술에 닿은 Rhubarb 입 모양 G" width="140"> | F 및 V 발음을 위해 윗니가 아랫입술에 닿는 모양입니다. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="혀가 윗니 뒤에 있는 Rhubarb 입 모양 H" width="140"> | 긴 L 발음을 위해 혀를 윗니 뒤로 올린 모양입니다. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="힘을 빼고 입술을 다문 Rhubarb 입 모양 X" width="140"> | 말 사이의 휴지기에 사용하는 편안한 대기 상태입니다. |

`A`부터 `F`까지는 기본 모양입니다. `G`, `H`, `X`는 캐릭터 아트워크가
지원하는 경우 애니메이션을 개선할 수 있는 확장 모양입니다.

`match`를 사용하여 입 모양을 속성 값에 매핑하세요. `_` 분기는 나머지
모양을 처리합니다.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

미리보기가 아직 분석 중인 동안에는 `mouth()`가 로딩 중임을 알립니다.
내보내기는 분석이 끝날 때까지 대기합니다.

입 모양 일러스트: Daniel Wolf.
