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

  void show()
  {
    y = height/2;
    texty = y-258;
    fadeVal.update();
    x.update();
    if (fadeVal.value>=10.0)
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

  void onOff()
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
