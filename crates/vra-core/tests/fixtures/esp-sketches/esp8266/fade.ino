void setup() { Serial.begin(115200); pinMode(LEDPIN, OUTPUT); }
void loop() { for (int d = 0; d <= 255; d += 15) { analogWrite(LEDPIN, d); delay(30); } Serial.println("faded"); for (int d = 255; d >= 0; d -= 15) { analogWrite(LEDPIN, d); delay(30); } }
