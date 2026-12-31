"""Generate synthetic test speech with the optional local Piper voice, without a microphone."""
from pathlib import Path
import subprocess
import sys
import wave

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root / "target/test-tools"))
from piper_tts import PiperVoice

data = root / "target/testdata"
voice = PiperVoice.load(data / "hi_IN-priyamvada-medium.onnx")
with wave.open(str(data / "hindi.wav"), "wb") as output:
    voice.synthesize_wav("नमस्ते दोस्तों। आज मौसम बहुत अच्छा है। हम कल सुबह दिल्ली जाने वाले हैं।", output)
subprocess.run(["ffmpeg","-v","error","-y","-i",str(data / "hindi.wav"),
                "-ar","16000","-ac","1","-f","s16le",str(data / "hindi.pcm")], check=True)
