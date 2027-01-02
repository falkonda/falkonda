# Robots for simulators

A robot that you put together here walks in ROS, Gazebo, MuJoCo or Isaac Sim a minute later, with its joints, masses and motors. And a robot
from there opens here as an assembly you can move, measure and change.

**When?** Before you build it: to teach it to walk, to try its program, or to see whether its motors are strong enough. Or when you have
the file of a bought arm and want to design the gripper for it.

## From an assembly to a simulator

1. Put the parts together with **Joint**, as in [Put parts together](assemblies.md). Give each joint its limits, or it turns without end.
2. Give every part its **Material**. A simulator needs to know what everything weighs, and the weight comes from it.
3. Pick nothing, and click **Robot for a simulator** at the right. It is also in **Export**, as **A robot simulator**.
4. Choose the kind of file, look at the numbers beside it, and click **Save file**.

| Kind | For | |
| --- | --- | --- |
| **URDF** | ROS, RViz, Isaac Sim, and most others | knows no closed loops |
| **SDF** | Gazebo, Drake | |
| **MJCF** | MuJoCo | the most complete: loops, motors, everything |

You get a folder with the name of the robot: the file itself, a mesh for each body, and what that simulator wants beside it. For ROS it is a
finished package with a file that shows the robot, for MuJoCo there is a `scene.xml` with a floor and light.

**What touches** is what bumps into things in the simulator. That is almost never the true shape, because thousands of triangles make it slow and
shaky. **Simple shapes** takes a box, a cylinder, a ball or a capsule where one fits well, and a tight skin elsewhere. Only where something
has to reach into a hollow, such as a gripper, take **Several skins**.

**Free to walk and fall** is for everything that is not bolted down: a dog, a car, a drone. Leave it off for an arm on a table.

**A motor in every joint** lets the robot stand by itself at once. Each one is as strong as what hangs on it asks for, and is told a place
to go to. When the assembly has motors on a circuit board, those are used instead.

Gears, belts and racks go along: one wheel turns the other there as it does here. A planetary gear works in MuJoCo only, and cams are left out.

## From a simulator to an assembly

Drop the file on the window, or open it with `Ctrl O`: `.urdf` and its recipe `.xacro`, `.sdf`, or the `.xml` of MuJoCo. The meshes have to lie where the file looks for them,
so take the whole folder of the robot.

- Each link is a component. Drag one, and it moves as far as its joint allows.
- The mass is that of the file. Pick a component to see it, and click **Weigh it by its material** to have it worked out instead.
- Fingers that go along with each other do so here too.
- Limits of force and speed, damping, motors and the shapes for contact stay in the project, and go out again as they came.
- When something of the file has no match here, you are told what.

The shapes are meshes. You can measure them, cut them open and build onto them. How to make a solid out of one is in [Meshes](meshes.md).

## Without a window

```
cad-app robot arm.cad arm.urdf       an assembly for ROS
cad-app robot dog.xml dog.sdf        from MuJoCo to Gazebo
cad-app robot dog.xml                only says what is in it
```

`cad-app robot --help` lists the rest.

## When it does not do what it should

| You see | Do this |
| --- | --- |
| It falls apart or shakes | A part has no material, or two parts that touch stand in each other. **Several skins** fits closer |
| It is far too heavy or too light | Look at the mass of each part. A motor that you drew as a solid block weighs as much as a block |
| An arm hangs a degree or two lower than drawn | Its motors give way like a spring. In MuJoCo, raise `kp` of the motor |
| It sinks to the floor | Its motors are off, or something stops them: in MuJoCo, look at the numbers under Control |
| A wheel of a closed loop hangs loose | URDF knows no loops. Take SDF or MJCF |
| "is left out" for a mesh | The file it names is not there. Get the whole folder, not only the one file |
| "the folder ... is not there" for a file ending in `.xacro` | It is made of pieces that lie in other packages. Get those too, and put their folders beside this one |

**Good to know.** Moving parts of a part, such as the balls of a bearing, only cost time in a simulator. Join them **Rigid**, and they become one link with their neighbour.
