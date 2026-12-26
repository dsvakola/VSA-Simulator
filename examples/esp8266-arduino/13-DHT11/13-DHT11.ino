/*
  DHT11 Temperature and Humidity
  Reads the temperature and humidity from a DHT11 sensor.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  This example needs the "DHT sensor library" by Adafruit. In the Arduino
  IDE open Sketch > Include Library > Manage Libraries, search for
  "DHT sensor library" and install it (also accept "Adafruit Unified
  Sensor" when asked).
  In VSA Simulator, click the DHT11 while simulating to change the air.

  The NodeMCU's pins are named D0 to D8 on the board, but the code uses the
  GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13.

  The circuit:
  - DHT11 VCC -> 3V3
  - DHT11 DATA -> D5 (GPIO14)
  - DHT11 GND -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 10 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 12 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

#include <DHT.h>

#define DHTPIN 14        // the DATA pin
#define DHTTYPE DHT11   // the sensor type

DHT dht(DHTPIN, DHTTYPE);

void setup() {
  Serial.begin(115200);
  dht.begin();
}

void loop() {
  delay(2000);   // the DHT11 can be read about once every 2 seconds

  float humidity = dht.readHumidity();
  float temperature = dht.readTemperature();   // in Celsius

  // isnan() is true if the reading failed (for example, a loose wire).
  if (isnan(humidity) || isnan(temperature)) {
    Serial.println("Could not read the DHT11. Check the wiring.");
    return;
  }

  Serial.print("Temperature: ");
  Serial.print(temperature, 0);
  Serial.print(" C   Humidity: ");
  Serial.print(humidity, 0);
  Serial.println(" %");
}
