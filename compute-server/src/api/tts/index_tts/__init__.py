"""Shared Python and native backends for IndexTTS 2.0 and 2.5."""
from typing import Literal

type IndexVersion = Literal["2.0", "2.5"]
MODEL_VERSIONS: dict[str, IndexVersion] = {
    "IndexTeam/IndexTTS-2": "2.0",
    "IndexTeam/IndexTTS-2.5": "2.5",
}
