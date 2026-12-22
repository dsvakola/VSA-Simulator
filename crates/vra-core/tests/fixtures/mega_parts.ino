// Mega 2560 with parts: servo, ultrasonic sensor, 74HC595 on hardware SPI,
// I2C LCD on pins 20/21, and a line on Serial1.
#include <Servo.h>
#include <SPI.h>
#include <Wire.h>
#include <LiquidCrystal_I2C.h>

Servo arm;
LiquidCrystal_I2C lcd(0x27, 16, 2);

void setup() {
  Serial.begin(9600);
  Serial1.begin(9600);
  arm.attach(44);
  arm.write(90);
  pinMode(30, OUTPUT);
  pinMode(31, INPUT);
  pinMode(49, OUTPUT);
  SPI.begin();
  digitalWrite(49, LOW);
  SPI.transfer(0xA5);
  digitalWrite(49, HIGH);
  lcd.init();
  lcd.backlight();
  lcd.setCursor(0, 0);
  lcd.print("Mega 2560 OK");
  Serial1.println("parts ready");
}

void loop() {
  digitalWrite(30, LOW);
  delayMicroseconds(2);
  digitalWrite(30, HIGH);
  delayMicroseconds(10);
  digitalWrite(30, LOW);
  unsigned long t = pulseIn(31, HIGH, 30000);
  Serial.print("echo ");
  Serial.print(t);
  Serial.println(" us");
  delay(100);
}
