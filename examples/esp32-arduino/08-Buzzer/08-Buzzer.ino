/*
  Buzzer Beeps
  Beeps a buzzer three times, then pauses.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - Buzzer + (long leg) -> D18 (GPIO18)
  - Buzzer - -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 10 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 20 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int BUZZER_PIN = 18;

// One beep of the given length, then the same length of silence.
void beep(int ms) {
  Serial.print("Beep for ");   // print a line in the Serial Monitor
  Serial.print(ms);
  Serial.println(" ms");
  digitalWrite(BUZZER_PIN, HIGH);
  delay(ms);
  digitalWrite(BUZZER_PIN, LOW);
  delay(ms);
}

void setup() {
  Serial.begin(115200);
  pinMode(BUZZER_PIN, OUTPUT);
}

void loop() {
  for (int i = 0; i < 3; i++) {   // three quick beeps...
    beep(150);
  }
  Serial.println("Pause");
  delay(1000);                    // ...then a pause
}
