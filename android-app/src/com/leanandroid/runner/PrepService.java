package com.leanandroid.runner;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Intent;
import android.os.Build;
import android.os.IBinder;

public class PrepService extends Service {
    @Override
    public void onCreate() {
        super.onCreate();
        String id = "prep";
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            NotificationChannel ch = new NotificationChannel(id, "Lean 数据准备", NotificationManager.IMPORTANCE_LOW);
            nm.createNotificationChannel(ch);
        }
        Notification.Builder b = Build.VERSION.SDK_INT >= 26 ? new Notification.Builder(this, id) : new Notification.Builder(this);
        b.setSmallIcon(android.R.drawable.stat_sys_download)
         .setContentTitle("Lean4 Android")
         .setContentText("正在准备 mathlib4 数据…")
         .setOngoing(true);
        startForeground(1, b.build());
    }
    @Override
    public int onStartCommand(Intent intent, int flags, int startId) { return START_NOT_STICKY; }
    @Override
    public IBinder onBind(Intent intent) { return null; }
}
