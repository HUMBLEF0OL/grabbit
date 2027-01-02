---
name: Scheduler and queues
title: Download scheduler and queues
headline: Queue it today. Download it tonight.
line: Queues started and stopped by the clock, a few files at a time, the computer off at the end.
lede: Put downloads in a queue and let the Scheduler start them when nobody needs the connection. When the queue is done, Grabbit can quit or turn the computer off.
description: Grabbit's queues and Scheduler: start downloads at night, stop them in the morning, stay under a data cap, turn the computer off.
group: organising
order: 110
since: 0.1.0
shot: /assets/screens/scheduler-light.webp
shot_alt: The Scheduler, a section of Options in the main window: the queues on the left, the Main download queue's Schedule tab on the right with Start download at, Daily and Stop download at
where: Downloads → Scheduler
help: queues-and-scheduler.md
---

## Downloads that wait their turn

A queue is a list of downloads that run in order, a few at a time. Click **Later** in
**Download file info**, or right-click downloads in the list and choose **Add to queue**. One
that hasn't started yet is under the **Waiting** tab, its row naming its queue; one stopped part-way
stays under **Active**. The **Scheduler** shows every file of each queue.

A queue runs four downloads at once by default. Set another number on its **Files in the
queue** tab, or 1 to fetch them one by one. A download that fails moves to the end and is tried
again 30 seconds later. Besides the **Main download queue**, you can make as many queues as you
like.

## Started and stopped by the clock

On a queue's **Schedule** tab, tick **Start download at** and choose a time, **Once at** a date
or **Daily** on the days you tick. **Stop download at** halts whatever is left, for example
before work in the morning. A queue can also start whenever Grabbit starts.

Grabbit has to be running for a schedule to fire. Closing the main window is fine: Grabbit keeps going
in the notification area.

## When the queue is done

Grabbit can open a file, such as a sound or a script, exit, or turn the computer off with **Shut
down**, **Sleep** or **Hibernate**. A 30-second countdown comes first, so if you are still at the
computer, **Cancel** stops it.

![The Scheduler's choices for when the queue is done, Turn off computer when done among them](images/help/overnight-done.webp)
*When the queue is done: open a file, quit Grabbit, or turn the computer off.*

## Woken up for the queue

<!--@coming 0.5-->

Tick **Wake the computer to run this queue** and a sleeping computer is woken a minute before
the start time, so the network is back when the queue begins. It stays awake while the queue
runs; afterwards its own sleep settings apply again. The line under the option says when the
next wake is, or why there can't be one.

The computer has to be asleep, not shut down. The power plan must allow wake timers:
the Scheduler says when it doesn't, and **Change** opens the setting. Grabbit never asks for an administrator's password.

## Under a data cap

**Download limits** keeps a capped internet plan in check: no more than a set number of
megabytes every few hours. When the limit is reached, downloads wait, and they carry on by
themselves when the period is over.

[Download overnight](guide-download-overnight.md) walks through it step by step.
