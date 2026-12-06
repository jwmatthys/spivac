import processing.core.*; 
import processing.data.*; 
import processing.event.*; 
import processing.opengl.*; 

import controlP5.*; 
import beads.*; 
import java.io.File; 

import java.util.HashMap; 
import java.util.ArrayList; 
import java.io.File; 
import java.io.BufferedReader; 
import java.io.PrintWriter; 
import java.io.InputStream; 
import java.io.OutputStream; 
import java.io.IOException; 

public class spivac2018 extends PApplet {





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

public void setup()
{
  
  //size (displayWidth, displayHeight);
  //frame.removeNotify();
  //frame.setUndecorated(true);
  //frame.setResizable(true);
  //frame.addNotify();
  
  background(0);
  divider = height/8.0f;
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
    .setMultiplier(-0.01f)
    .setRange(0, 10)
    .setId(5);
  gui.addNumberbox("expBox")
    .setValue(1)
    .setPosition(width-110, height-17)
    .setSize(40, 17)
    .setMultiplier(-0.01f)
    .setRange(0, 3)
    .setId(6);
  ac = new AudioContext();
  ob = new OscillatorBank(ac, Buffer.SINE, depth);
  gn = new Gain(ac, 1, 0.1f);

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

public void draw()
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

public void loadAnimate()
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


public void labels()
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

public float hearFreq(int ii)
{
  float val = manipulate(parse.nthFreq(currentData, ii));
  return val;
}

public void sound()
{
  gn.setGain(maxGain);
}

public void soundOff()
{
  gn.setGain(0);
}

public void controlEvent(ControlEvent theEvent)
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

public void drop (File file)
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

public float translateValue(String st)
{
  float result = 0;
  char m = st.charAt(0);
  if (m=='m' || m=='M')
    result = mtof(PApplet.parseFloat(st.substring(1)));
  else
    result = PApplet.parseFloat(st);
  return result;
}

public float mtof(float m)
{
  float f = 440*pow(2, ((m-69)/12));
  return f;
}

public void temperament()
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

public void setPivot()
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

public void mouseMoved()
{
  if (mouseY<=divider&&isGraphSelected)
  {
    cursor(CROSS);
    currentData = PApplet.parseInt(map(mouseX, 0, width, 0, parse.dataSize));
    setTargets();
  } else
    cursor(ARROW);
}

public void setTargets()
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

public float scaleFreq(float x)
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

public float manipulate(float x)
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

public float manipFreq(float x)
{
  float val = manipulate(x);
  val = log(val);
  if (val<0)
    val = 0;
  return val;
}

public void header()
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
    float x = map(ii, -0.5f, parse.dataSize-0.5f, 0, width);
    float y = map(parse.getContour(ii), 0, parse.maxContour*1.05f, 0, divider/2);
    line(x, divider/2-y, x, divider/2+y);
  }
  stroke(255);
  float x = map(currentData, -0.5f, parse.dataSize-0.5f, 0, width);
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

public void showData()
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

public String dataString(int ii)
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

public float keynum (float freq)
{
  float k = 9+(12*(log((32*freq)/440.0f)/log(2)));
  return k;
}

public String diffString(int ii)
{
  float val = manipulate(parse.nthFreq(currentData, ii));
  String s = "";
  float d = difference(val);
  s = nfp(d, 0, 2);
  return s;
}

public float difference(float freq)
{
  float k = keynum (freq);
  float diff = k-round(k);
  return diff;
}

public String name (float freq)
{
  float midi = keynum(freq);
  int k = max(round(midi), 0);
  return notes[(k%12)];
}

public int octave (float freq) {
  float midi = keynum(freq);
  int k = max(round(midi), 0);
  int o = (k/12)-1;
  return o;
}

public void mousePressed()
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

public void keyPressed()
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

public String writeNames(int ii)
{
  float val = manipulate(parse.nthFreq(currentData, ii));
  String s = "";
  s = name(val)+octave(val)+"("+nfp(difference(val), 0, 2)+")";
  return s;
}

public void writeData()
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

public void exitProgram()
{
  writer.end();
  exit();
}

public void stop()
{
  writer.end();
}

class Instructions
{
  String[] lines;
  PFont font;
  int y;
  float texty;
  boolean fade;
  boolean on;
  Integrator fadeVal;
  Integrator x;

  Instructions()
  {
    lines = loadStrings("instructions.txt");
    on = false;
    fade = false;
    fadeVal = new Integrator();
    font = createFont("SourceSansPro-Regular", 48);
    x = new Integrator();
    y = height/2;
  }

  public void show()
  {
    y = height/2;
    texty = y-258;
    fadeVal.update();
    x.update();
    if (fadeVal.value>=10.0f)
    {
      stroke(255,255,255,fadeVal.value);
      strokeWeight(1);
      fill(100,100,100,fadeVal.value);
      rectMode(CENTER);
      rect(x.value-200,y,400,592);
      fill(255,255,0,fadeVal.value);
      textFont(font);
      textSize(24);
      textAlign(CENTER);
      text("Sp.I.V.A.C.",x.value-200,texty);
      fill(255,255,255,fadeVal.value);
      textSize(12);
      texty += 14;
      text("Spectral Information Visual Aid for Composers",x.value-200,texty);
      texty += 12;
      textAlign(LEFT);
      for (int ii=0; ii<lines.length; ii++)
      {
        texty += 13;
        text(lines[ii],x.value-384,texty);
      }
    }
  }

  public void onOff()
  {
    fade = !fade;
    if (fade)
    {
      fadeVal.target(255);
      x.target(width/2+200);
    }
    else
    {
      fadeVal.target(0);
      x.target(0);
    }
  }
}
class Integrator
{

  final float DAMPING = 0.4f;
  final float ATTRACTION = 0.15f;

  float value;
  float vel;
  float accel;
  float force;
  float mass = 1;

  float damping = DAMPING;
  float attraction = ATTRACTION;
  boolean targeting;
  float target;


  Integrator()
  {
  }


  Integrator(float value)
  {
    this.value = value;
  }


  Integrator(float value, float damping, float attraction)
  {
    this.value = value;
    this.damping = damping;
    this.attraction = attraction;
  }


  public void set(float v)
  {
    value = v;
  }


  public void update()
  {
    if (targeting)
    {
      force += attraction * (target - value);      
    }

    accel = force / mass;
    vel = (vel + accel) * damping;
    value += vel;
    force = 0;
  }


  public void target(float t)
  {
    targeting = true;
    if (t>0)
    target = t;
    else target = 0;
  }


  public void noTarget()
  {
    targeting = false;
  }
}
class WriteFile
{
  PrintWriter fileOut;
  String filenameOut;
  
  WriteFile()
  {
    filenameOut = "";
    fileOut = createWriter("temp.txt");
  }
  
  public void openWriter(String fn)
  {
    fileOut.flush();
    fileOut.close();
    String dateStamp = nf(month(),2)+nf(day(),2)+nf(year()-2000,2)+"_"+nf(hour(),2)+nf(minute(),2);
    String[] path = split(fn,'.');
    String newfn = path[0]+"_"+dateStamp+".txt";
    println("Creating file "+newfn+".");
    fileOut = createWriter(newfn);
  }
  
  public void addLine(String x)
  {
    fileOut.println(x);
  }
  
  public void end()
  {
    fileOut.flush();
    fileOut.close();
  }
}
class Parse
{
  QSort2 qsort;
  int dataSize, maxPartials;
  float maxContour;
  float fMax, fMin, aMax, aMin;
  float[][] freq;
  float[][] amp;
  float[] time;
  float[] contour;
  String[] lines;
  boolean loaded;
  String fullpath, shortName;

  Parse()
  {
    loaded = false;
    maxPartials = 1;
    maxContour = 0.0f;
    dataSize = 1;
    qsort = new QSort2();
  }

  public void go()
  { 
    loaded = false;
    selectInput("Select SPEAR analysis to process:", "parse.drop");
    /*    if (fn != null)
     {
     setName(fn);
     loadData(fn);
     loaded = true;
     }*/
  }

  public void setName(String f)
  {
    String[] s = split(f, '.');
    shortName = s[0];
  }

  public void loadData(String fn)
  {
    fullpath = fn;
    println("opening file "+fn);
    lines = loadStrings(fn);
    String[] id = split(lines[0], ' ');
    if (id[0].equals("SpIVAC:"))
    {
      importSpivac();
    } else if (id[0].equals("pd-spivac")) 
    {
      importPd();
    } else
    {
      String[] splitline = split(lines[3], ' ');
      dataSize = PApplet.parseInt(splitline[1]);
      findMaxPartials();
      freq = new float[dataSize][maxPartials];
      amp = new float[dataSize][maxPartials];
      time = new float[dataSize];
      contour = new float[dataSize];
      for (int ii=0; ii<dataSize; ii++)
      {
        time[ii] = 0.0f;
        contour[ii] = 0.0f;
        for (int kk=0; kk<maxPartials; kk++)
        {
          freq[ii][kk] = 0.0f;
          amp[ii][kk] = 0.0f;
        }
      }
      setData();
      sortData();
    }
    if (maxPartials < depth) depth = maxPartials;
  }

  public void importSpivac()
  {
    dataSize = (lines.length-2)/6;
    println("importing SpIVAC file: "+dataSize+ " elements.");
    findMaxSpivacPartials();
    freq = new float[dataSize][maxPartials];
    amp = new float[dataSize][maxPartials];
    time = new float[dataSize];
    contour = new float[dataSize];
    for (int ii=0; ii<dataSize; ii++)
    {
      time[ii] = 0.0f;
      contour[ii] = 0.0f;
      for (int kk=0; kk<maxPartials; kk++)
      {
        freq[ii][kk] = 0.0f;
        amp[ii][kk] = 0.0f;
      }
    }
    setSpivacData();
  }

  public void importPd()
  {
    dataSize = lines.length-1;
    println("importing Pd SpIVAC file: "+dataSize+" elements.");
    for (int ii=1; ii<lines.length; ii++)
    {
      int tempPartials = PApplet.parseInt(split(lines[ii],' ')[1]);
      if (tempPartials > maxPartials) maxPartials = tempPartials;
    }
        freq = new float[dataSize][maxPartials];
    amp = new float[dataSize][maxPartials];
    time = new float[dataSize];
    contour = new float[dataSize];
    for (int ii=0; ii<dataSize; ii++)
    {
      time[ii] = 0.0f;
      contour[ii] = 0.0f;
      for (int kk=0; kk<maxPartials; kk++)
      {
        freq[ii][kk] = 0.0f;
        amp[ii][kk] = 0.0f;
      }
    }
    setPdData();
  }

  public void findMaxSpivacPartials()
  {
    maxPartials = 1;
    for (int ii=0; ii<dataSize; ii++)
    {
      String[] oneLine = split(lines[nthSpivacFreqLine(ii)], ' ');
      maxPartials = max(maxPartials, oneLine.length-3);
    }
    println("max number of partials: "+maxPartials);
  }

  public int nthSpivacTimeLine(int index)
  {
    int val = 6*index + 2;
    return val;
  }

  public int nthSpivacFreqLine(int index)
  {
    int val = 6*index + 3;
    return val;
  }

  public int nthSpivacAmpLine(int index)
  {
    int val = 6*index + 4;
    return val;
  }
  public void sortData()
  {
    for (int ii=0; ii<dataSize; ii++)
    {
      qsort.go(amp[ii], freq[ii]);
    }
  }

  public void setData()
  {
    aMax = 0;
    aMin = 1;
    fMax = 0;
    fMin = 44100;
    maxContour = 0.0f;
    float f, a;
    String[] splitline;
    for (int ii=0; ii<dataSize; ii++)
    {
      contour[ii]=0.0f;
      splitline = split(lines[ii+5], ' ');
      time[ii] = PApplet.parseFloat(splitline[0]);
      for (int kk=0; kk<PApplet.parseInt(splitline[1]); kk++)
      {
        f = PApplet.parseFloat(splitline[freqpos(kk)]);
        a = PApplet.parseFloat(splitline[amppos(kk)]);
        fMax = max(f, fMax);
        fMin = min(f, fMin);
        aMax = max(a, aMax);
        aMin = min(a, aMin);
        freq[ii][kk] = f;
        amp[ii][kk] = a;
        contour[ii]+=a;
      }
      maxContour = max(contour[ii], maxContour);
    }
  }

  public void setSpivacData()
  {
    aMax = 0;
    aMin = 1;
    fMax = 0;
    fMin = 44100;
    maxContour = 0.0f;
    float f, a;
    String[] aline, fline, tline;
    for (int ii=0; ii<dataSize; ii++)
    {
      contour[ii] = 0.0f;
      aline = split(lines[nthSpivacAmpLine(ii)], ' ');
      fline = split(lines[nthSpivacFreqLine(ii)], ' ');
      tline = split(lines[nthSpivacTimeLine(ii)], ' ');
      time[ii] = PApplet.parseFloat(tline[1]);
      int numPartials = aline.length-3;
      for (int kk=0; kk<numPartials; kk++)
      {
        f = PApplet.parseFloat(fline[kk+3]);
        a = PApplet.parseFloat(aline[kk+3]);
        fMax = max(f, fMax);
        fMin = min(f, fMin);
        aMax = max(a, aMax);
        aMin = min(a, aMin);
        freq[ii][numPartials-kk-1] = f;
        amp[ii][numPartials-kk-1] = a;
        contour[ii]+=a;
      }
      maxContour = max(contour[ii], maxContour);
    }
  }

  public void setPdData()
  {
    aMax = 0;
    aMin = 1;
    fMax = 0;
    fMin = 44100;
    maxContour = 0.0f;
    for (int ii=0; ii<dataSize; ii++)
    {
      contour[ii] = 0.0f;
      String[] thisline = split(lines[ii+1], ' ');
      time[ii] = PApplet.parseFloat(thisline[0]);
      int numPartials = PApplet.parseInt(thisline[1]);
      for (int kk=0; kk<numPartials; kk++)
      {
        float f = PApplet.parseFloat(thisline[3+(kk*3)]);
        float a = PApplet.parseFloat(thisline[4+(kk*3)]);
        fMax = max(f, fMax);
        fMin = min(f, fMin);
        aMax = max(a, aMax);
        aMin = min(a, aMin);
        freq[ii][numPartials-kk-1] = f;
        amp[ii][numPartials-kk-1] = a;
        contour[ii]+=a;
      }
      maxContour = max(contour[ii], maxContour);
    }
  }

  public void findMaxPartials()
  {
    maxPartials = 1;
    String[] eachline;
    for (int ii=0; ii<dataSize; ii++)
    {
      eachline = split(lines[ii+5], ' ');
      maxPartials = max(maxPartials, PApplet.parseInt(eachline[1]));
    }
  }

  public int freqpos(int n)
  {
    int f = (3*n)+3;
    return f;
  }

  public int amppos(int n)
  {
    int a = (3*n)+4;
    return a;
  }

  public float nthFreq(int pos, int n)
  {
    float val = 0.0f;
    if (pos<freq.length&&n<freq[0].length)
    {
      val = freq[pos][maxPartials - (n+1)];
    }
    return val;
  }

  public float nthAmp(int pos, int n)
  {
    float val = 0.0f;
    if (pos<amp.length&&n<amp[0].length)
    {
      val = amp[pos][maxPartials - (n+1)];
    }
    return val;
  }

  public float getTime(int pos)
  {
    float val = 0.0f;
    if (pos<time.length)
    {
      val = time[pos];
    }
    return val;
  }

  public float getContour(int pos)
  {
    float val = 0.0f;
    if (pos<contour.length&&pos>=0)
    {
      val = contour[pos];
    }
    return val;
  }
}

class QSort2
{
  int num;
  float temp;
  float testMin;
  int testMinPos;

  public void go (float a[], float b[])
  {
    num = a.length;
    qsort (a, b, 0, num-1);
  }

  public void qsort (float[] a, float[] b, int left, int right)
  {
    int pivot2, l_hold, r_hold;
    float pivota, pivotb;
    l_hold = left;
    r_hold = right;
    pivota = a[left];
    pivotb = b[left];

    while (left < right)
    {
      while ((a[right] >= pivota) && (left < right))
      right--;
      if (left != right)
      {
        a[left] = a[right];
        b[left] = b[right];
        left++;
      }
      while ((a[left] <= pivota) && (left < right))
      left++;
      if (left != right)
      {
        a[right] = a[left];
        b[right] = b[left];
        right--;
      }
    }

    a[left] = pivota;
    b[left] = pivotb;
    pivot2 = left;
    left = l_hold;
    right = r_hold;
    if (left < pivot2)
    qsort(a, b, left, pivot2-1);
    if (right > pivot2)
    qsort(a, b, pivot2+1, right);
  }
}

  public void settings() {  size (1024, 660);  smooth(); }
  static public void main(String[] passedArgs) {
    String[] appletArgs = new String[] { "spivac2018" };
    if (passedArgs != null) {
      PApplet.main(concat(appletArgs, passedArgs));
    } else {
      PApplet.main(appletArgs);
    }
  }
}
