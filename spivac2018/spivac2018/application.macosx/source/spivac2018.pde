import controlP5.*;
import beads.*;
import java.io.File;

boolean newSize = false;

AudioContext ac;
OscillatorBank ob;
Gain gn;
float maxGain = 1;

boolean playSound = false;
int maxVoices = 30;

Integrator[] xpos;
Integrator[] ypos;
Integrator[] tsize;

Parse parse;
ControlP5 gui;
int maxDepth = 30;
int depth = 16;
int currentData = 0;
float divider;
int whichDisplay = 0;
PFont font;
float manipAdd = 0;
float manipMult = 1;
float manipExp = 1;
float pivot = 0;

WriteFile writer;
String notenames;
String[] notes;
boolean isFileOpen = false;
int showLoad = 0;
boolean isGraphSelected = true;
int selectedPartial = -1;

Instructions instructions;

void setup()
{
  size (1024, 660);
  //size (displayWidth, displayHeight);
  //frame.removeNotify();
  //frame.setUndecorated(true);
  //frame.setResizable(true);
  //frame.addNotify();
  smooth();
  background(0);
  divider = height/8.0;
  parse = new Parse();
  xpos = new Integrator[maxDepth];
  ypos = new Integrator[maxDepth];
  tsize = new Integrator[maxDepth];
  for (int ii=0; ii<maxDepth; ii++)
  {
    xpos[ii] = new Integrator(0);
    ypos[ii] = new Integrator(0);
    tsize[ii] = new Integrator(0);
  }
  gui = new ControlP5(this);
  gui.addButton("Load")
    .setPosition(width-40, height-17)
    .setSize(40, 17)
    .setId(1);
  gui.addButton("Help")
    .setPosition(1, height-17)
    .setSize(40, 17)
    .setId(2);
  gui.addNumberbox("pivotBox")
    .setValue(0)
    .setPosition(width-350, height-17)
    .setSize(60, 17)
    .setMultiplier(-1)
    .setRange(0, 5000)
    .setId(3);
  gui.addNumberbox("addBox")
    .setValue(0)
    .setPosition(width-260, height-17)
    .setSize(50, 17)
    .setMultiplier(-1)
    .setId(4);
  gui.addNumberbox("multBox")
    .setValue(1)
    .setPosition(width-180, height-17)
    .setSize(40, 17)
    .setMultiplier(-0.01)
    .setRange(0, 10)
    .setId(5);
  gui.addNumberbox("expBox")
    .setValue(1)
    .setPosition(width-110, height-17)
    .setSize(40, 17)
    .setMultiplier(-0.01)
    .setRange(0, 3)
    .setId(6);
  ac = new AudioContext();
  ob = new OscillatorBank(ac, Buffer.SINE, depth);
  gn = new Gain(ac, 1, 0.1);

  //gn.addInput(wp);
  gn.addInput(ob);
  ac.out.addInput(gn);

  ac.start();

  setTargets();

  writer = new WriteFile();
  //font = loadFont("FreeSans-48.vlw");
  font = createFont("SourceSansPro-Regular", 48);
  notenames = "C C# D Eb E F F# G G# A Bb B";
  notes = split(notenames, ' ');

  instructions = new Instructions();
}

void draw()
{
  background(0);
  stroke(255);
  line(0, divider, width, divider);
  labels();

  if (parse.loaded)
  {
    header();
    showData();
  } else
  {
    textFont(font);
    float t = map(constrain(millis(), 0, 15000), 0, 15000, 255, 0);
    fill(255, t, 0);
    textAlign(CENTER);
    textSize(64);
    text("Sp.I.V.A.C.", width/2, height/2);
    textSize(14);
    text("Spectral Information Visual Aid for Composers", width/2, 32+height/2);
  }
  loadAnimate();
  instructions.show();
}

void loadAnimate()
{
  if (showLoad>0)
  {
    strokeWeight(18);
    float h = map(showLoad, 15, 0, 255, 0);
    float len = map(showLoad, 15, 0, 0, width-270);
    stroke(255, h, 0);
    line(0, height-5, len, height-5);
    showLoad--;
    strokeWeight(1);
  }
}


void labels()
{
  fill(255);
  textFont(font);
  textSize(24);
  textAlign(RIGHT);
  text("+", width-264, height-1);
  text("*", width-185, height+5);
  text("^", width-115, height+3);
  textSize(12);
  text("pivot", width-355, height-4);
}

float hearFreq(int ii)
{
  float val = manipulate(parse.nthFreq(currentData, ii));
  return val;
}

void sound()
{
  gn.setGain(maxGain);
}

void soundOff()
{
  gn.setGain(0);
}

void controlEvent(ControlEvent theEvent)
{
  switch(theEvent.getController().getId())
  {
  case 1: //load
    playSound = false;
    soundOff();
    parse.loaded = false;
    selectInput("Select SPEAR analysis to process:", "drop");
    writer.end();
    isFileOpen=false;
    gui.getController("pivotBox").setValue(0);
    gui.getController("addBox").setValue(0);
    gui.getController("multBox").setValue(1);
    gui.getController("expBox").setValue(1);
    pivot = 0;
    manipAdd = 0;
    manipMult = 1;
    manipExp = 1;
    isGraphSelected = true;
    break;
  case 2: // help
    instructions.onOff();
    break;
  }
}

void drop (File file)
{ 
  if (file.getName().endsWith("txt"))
  {
    String fn = file.getName();
    String[] s = split(fn, '.');
    parse.shortName = s[0];
    parse.loadData(file.getPath());
    parse.loaded = true;
  }
}

public void pivotBox(float theValue)
{
  pivot = theValue;
  setTargets();
}

public void addBox(float theValue)
{
  manipAdd = theValue;
  setTargets();
}

public void multBox(float theValue)
{
  manipMult = theValue;
  setTargets();
}

public void expBox(float theValue)
{
  manipExp = theValue;
  setTargets();
}

/*
void actionPerformed(GUIEvent e)
 {
 if (e.getSource()==load)
 {
 playSound = false;
 soundOff();
 parse.go();
 writer.end();
 isFileOpen=false;
 //t1.setValue("0");
 //t2.setValue("1");
 //t3.setValue("1");
 //p.setValue("0");
 pivot = 0;
 manipAdd = 0;
 manipMult = 1;
 manipExp = 1;
 isGraphSelected = true;
 }
 if (e.getSource()==help)
 instructions.onOff();
 if (e.getMessage().equals("Completed"))
 {
 manipAdd = translateValue(t1.getValue());
 manipMult = translateValue(t2.getValue());
 manipExp = translateValue(t3.getValue());
 pivot = translateValue(p.getValue());
 t1.setValue(nf(manipAdd,0,2));
 t2.setValue(nf(manipMult,0,2));
 t3.setValue(nf(manipExp,0,2));
 p.setValue(nf(pivot,0,3));
 setTargets();
 }
 */

float translateValue(String st)
{
  float result = 0;
  char m = st.charAt(0);
  if (m=='m' || m=='M')
    result = mtof(float(st.substring(1)));
  else
    result = float(st);
  return result;
}

float mtof(float m)
{
  float f = 440*pow(2, ((m-69)/12));
  return f;
}

void temperament()
{
  float f = 0;
  float untempered = parse.nthFreq(currentData, selectedPartial);
  float tempered = mtof(round(keynum(untempered)));
  f = tempered / untempered;
  println (f);
  manipMult = f;
  gui.getController("multBox").setValue(manipMult);
  //t1.setValue(nf(manipAdd,0,2));
  //t2.setValue(nf(manipMult,0,2));
  //t3.setValue(nf(manipExp,0,2));
  //p.setValue(nf(pivot,0,3));
  setTargets();
}

void setPivot()
{
  pivot = parse.nthFreq(currentData, selectedPartial);
  manipMult = 1;
  manipExp = 1;
  pivot += manipAdd;
  gui.getController("pivotBox").setValue(pivot);
  //t1.setValue(nf(manipAdd,0,2));
  //t2.setValue(nf(manipMult,0,2));
  //t3.setValue(nf(manipExp,0,2));
  //p.setValue(nf(pivot,0,3));
  setTargets();
}

void mouseMoved()
{
  if (mouseY<=divider&&isGraphSelected)
  {
    cursor(CROSS);
    currentData = int(map(mouseX, 0, width, 0, parse.dataSize));
    setTargets();
  } else
    cursor(ARROW);
}

void setTargets()
{
  if (parse.loaded)
  {
    for (int ii=0; ii<depth; ii++)
    {
      xpos[ii].target(map(ii, -2, depth, 0, width));
      float ytemp = map(manipFreq(parse.nthFreq(currentData, ii)), scaleFreq(20000), scaleFreq(20), divider, height);
      if (ytemp < divider + 15)
        ytemp = divider + 15;
      ypos[ii].target(ytemp);
      tsize[ii].target(map(parse.nthAmp(currentData, ii), parse.aMin, parse.aMax, 12, 48));
    }

    if (playSound)
    {
      println();
      float[][] f_and_a = new float[depth][2];
      float maxa=0;
      for (int ii=0; ii<depth; ii++)
      {
        maxa = max(maxa, parse.nthAmp(currentData, ii));
      }
      for (int ii=0; ii<depth; ii++)
      {
        f_and_a[ii][1] = map(parse.nthAmp(currentData, ii), 0, maxa, 0, 1);
        f_and_a[ii][0] = hearFreq(ii);
        //print(" f: "+f_and_a[ii][0]+", ampout: "+f_and_a[ii][1]);
      }
      ob.setFrequenciesAndGains(f_and_a);
    }
  }
}

float scaleFreq(float x)
{
  float val = 0;
  if (x>0)
  {
    val = x;
    val = log(val);
  }
  if (val < 0)
    val = 0;
  return val;
}

float manipulate(float x)
{
  float val = 0;
  if (x>0)
  {
    val  = x + manipAdd;
    val -= pivot;
    val *= manipMult;
    float e = pow(abs(val), manipExp);
    if (val<=0)
      e *= -1;
    val = e;
    val += pivot;
  }
  val = constrain(val, 0, 20000);
  return val;
}

float manipFreq(float x)
{
  float val = manipulate(x);
  val = log(val);
  if (val<0)
    val = 0;
  return val;
}

void header()
{
  if (isGraphSelected)
  {
    noStroke();
    fill(60);
    rectMode(CORNER);
    rect(0, 0, width, divider-1);
  }
  stroke(200);
  for (int ii=0; ii<parse.dataSize; ii++)
  {
    float x = map(ii, -0.5, parse.dataSize-0.5, 0, width);
    float y = map(parse.getContour(ii), 0, parse.maxContour*1.05, 0, divider/2);
    line(x, divider/2-y, x, divider/2+y);
  }
  stroke(255);
  float x = map(currentData, -0.5, parse.dataSize-0.5, 0, width);
  line(x, 0, x, divider);
  textFont(font);
  textSize(12);
  textAlign(LEFT);
  fill(255);
  text(parse.shortName, 5, divider+15);
  textAlign(RIGHT);
  text(nf(parse.getTime(currentData), 0, 2)+" sec", width-5, 15);
  if (whichDisplay==0)
    text("VIEW: freq", width-5, divider+15);
  if (whichDisplay==1)
    text("VIEW: midi", width-5, divider+15);
  if (whichDisplay==2)
    text("VIEW: name", width-5, divider+15);
}

void showData()
{
  if (pivot>0)
  {
    stroke(100);
    float py = map(scaleFreq(pivot), scaleFreq(20), scaleFreq(20000), height, divider);
    line(0, py, width, py);
    noStroke();
  }
  textFont(font);
  for (int ii=0; ii<depth; ii++)
  {
    tsize[ii].update();
    xpos[ii].update();
    ypos[ii].update();
    if (tsize[ii].value > 0) {
      fill(255, map(ii, 0, depth, 0, 255), 0);
      if (ii==selectedPartial)
        fill(255);
      textSize(tsize[ii].value);
      textAlign(CENTER);
      text(dataString(ii), xpos[ii].value, ypos[ii].value);
      if (whichDisplay==2)
      {
        textSize(11);
        text(diffString(ii), xpos[ii].value, ypos[ii].value+11);
      }
    }
  }
}

String dataString(int ii)
{
  String t = "";
  float val = manipulate(parse.nthFreq(currentData, ii));

  if (whichDisplay==0)
  {
    t = nf(val, 0, 2);
  }
  if (whichDisplay==1)
  {
    t = nf(keynum(val), 0, 2);
  }
  if (whichDisplay==2)
  {
    t = name(val)+octave(val);
  }
  return t;
}

float keynum (float freq)
{
  float k = 9+(12*(log((32*freq)/440.0)/log(2)));
  return k;
}

String diffString(int ii)
{
  float val = manipulate(parse.nthFreq(currentData, ii));
  String s = "";
  float d = difference(val);
  s = nfp(d, 0, 2);
  return s;
}

float difference(float freq)
{
  float k = keynum (freq);
  float diff = k-round(k);
  return diff;
}

String name (float freq)
{
  float midi = keynum(freq);
  int k = max(round(midi), 0);
  return notes[(k%12)];
}

int octave (float freq) {
  float midi = keynum(freq);
  int k = max(round(midi), 0);
  int o = (k/12)-1;
  return o;
}

void mousePressed()
{
  if (mouseButton==LEFT)
  {
    if (mouseY<=divider)
      isGraphSelected = !isGraphSelected;
    else
    {
      isGraphSelected = false;
      int closest = 0;
      float closestDist = width*height;
      for (int ii=0; ii<depth; ii++)
      {
        float testDist = dist(mouseX, mouseY, xpos[ii].value, ypos[ii].value);
        if (testDist < closestDist)
        {
          closest = ii;
          closestDist = testDist;
        }
      }
      if (closestDist>30)
        closest = -1;
      selectedPartial = closest;
    }
  }
  if (mouseButton==RIGHT)
  {
    if (isFileOpen)
    {
      writeData();
    } else
    {
      if (parse.loaded)
      {
        isFileOpen=true;
        writer.openWriter(parse.fullpath);
        writer.addLine("SpIVAC: "+parse.fullpath);
        writer.addLine("");
        writeData();
      }
    }
  }
}

void keyPressed()
{
  if (key=='h' || key=='H')
  {
    instructions.onOff();
  }
  if (key=='s'||key=='S')
  {
    playSound = !playSound;
    if (playSound) sound();
    else soundOff();
  }
  if (key==' ')
    whichDisplay=(whichDisplay+1)%3;
  if (key=='t' || key=='T')
    if (selectedPartial >=0)
    {
      pivot = 0;
      temperament();
    }
  if (key=='p' || key=='P')
    if (selectedPartial >=0)
    {
      setPivot();
    }
  if (key=='r' || key=='R')
  {
    gui.getController("pivotBox").setValue(0);
    gui.getController("addBox").setValue(0);
    gui.getController("multBox").setValue(1);
    gui.getController("expBox").setValue(1);
  }
  if (keyCode==UP)
    depth++;
  if (keyCode==DOWN)
    depth--;
  if (key=='x' || key=='X')
  {
    if (isFileOpen)
    {
      writeData();
    } else
    {
      if (parse.loaded)
      {
        isFileOpen=true;
        writer.openWriter(parse.fullpath);
        writer.addLine("SpIVAC: "+parse.fullpath);
        writer.addLine("");
        writeData();
      }
    }
  }
  if (keyCode==LEFT&&isGraphSelected)
    currentData--;
  if (keyCode==RIGHT&&isGraphSelected)
    currentData++;
  if (key=='q'||key=='Q'||keyCode==ESC)
    exitProgram();
  depth = constrain(depth, 1, maxDepth);
  ob.setNumOscillators(depth);
  currentData = constrain(currentData, 0, parse.dataSize-1);
  setTargets();
}

String writeNames(int ii)
{
  float val = manipulate(parse.nthFreq(currentData, ii));
  String s = "";
  s = name(val)+octave(val)+"("+nfp(difference(val), 0, 2)+")";
  return s;
}

void writeData()
{
  if (parse.loaded)
  {
    showLoad = 15;
    println("Adding time "+parse.getTime(currentData)+" to file.");
    int holdDisplay = whichDisplay;
    String label = "TIME: "+parse.getTime(currentData)+" sec. -- SPECTRAL TRANSPOSITION: Pivot: "+pivot+", Addition: "+manipAdd+", Multiplication: "+manipMult+", Exponent: "+manipExp;
    writer.addLine(label);

    String data = "  Freq:";
    whichDisplay = 0;
    for (int ii=0; ii<depth; ii++)
    {
      data = data +" "+ dataString(ii);
    }
    writer.addLine(data);

    data = "  AMP:";
    for (int ii=0; ii<depth; ii++)
    {
      data = data +" "+ parse.nthAmp(currentData, ii);
    }
    writer.addLine(data);

    data = "  MIDI:";
    whichDisplay = 1;
    for (int ii=0; ii<depth; ii++)
    {
      data = data +" "+ dataString(ii);
    }
    writer.addLine(data);

    data = "  Name:";
    for (int ii=0; ii<depth; ii++)
    {
      data = data +" "+ writeNames(ii);
    }
    writer.addLine(data);
    writer.addLine("");

    whichDisplay = holdDisplay;
  }
}

void exitProgram()
{
  writer.end();
  exit();
}

void stop()
{
  writer.end();
}
